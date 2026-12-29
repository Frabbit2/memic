#![no_std]
#![no_main]

use embassy_executor::Spawner;
use embassy_futures::join::join;
use embassy_rp::bind_interrupts;
use embassy_rp::dma::{self, Channel as DmaChannel};
use embassy_rp::gpio::{Level, Output, Pull};
use embassy_rp::peripherals::{DMA_CH0, PIO0, USB};
use embassy_rp::pio::{
    Config as PioConfig, Direction, FifoJoin, InterruptHandler as PioIrq, Pio, ShiftConfig,
    ShiftDirection,
};
use embassy_rp::pio_programs::clock_divider::calculate_pio_clock_divider_x256;
use embassy_rp::uid::uid_hex;
use embassy_rp::usb::{Driver, InterruptHandler as UsbIrq};
use embassy_usb::class::uac::device::source::{self, AudioSource, FeatureUnitControls, State};
use embassy_usb::class::uac::device::{Channel, SampleWidth, Volume};
use embassy_usb::driver::{Endpoint as _, EndpointIn as _};
use embassy_usb::{Builder, Config};
use panic_halt as _;

bind_interrupts!(struct Irqs {
    USBCTRL_IRQ => UsbIrq<USB>;
    PIO0_IRQ_0  => PioIrq<PIO0>;
    DMA_IRQ_0   => dma::InterruptHandler<DMA_CH0>;
});

const SAMPLE_RATE_HZ: u32 = 48_000;
const RATES: [u32; 1] = [SAMPLE_RATE_HZ];
const CHANNELS: [Channel; 1] = [Channel::LeftFront];
const WIDTH: SampleWidth = SampleWidth::Width3Byte;
const SAMPLES_PER_PKT: usize = SAMPLE_RATE_HZ as usize / 1000; // 48
const PACKET_LEN: usize = SAMPLES_PER_PKT * (WIDTH as usize);  // 144 bytes
const DMA_WORDS: usize = SAMPLES_PER_PKT * 2;                  // 96 words (48 L+R pairs)

// Exact linear gain in Q15 (32768 = 0 dB) for -100..=0 dB in 1 dB steps
#[rustfmt::skip]
const DB_TO_Q15: [u16; 101] = [
        0,     0,     0,     0,     1,     1,     1,     1,     1,     1, // -100..-91
        1,     1,     1,     1,     2,     2,     2,     2,     3,     3, //  -90..-81
        3,     4,     4,     5,     5,     6,     7,     7,     8,     9, //  -80..-71
       10,    12,    13,    15,    16,    18,    21,    23,    26,    29, //  -70..-61
       33,    37,    41,    46,    52,    58,    65,    73,    82,    92, //  -60..-51
      104,   116,   130,   146,   164,   184,   207,   232,   260,   292, //  -50..-41
      328,   368,   413,   463,   519,   583,   654,   734,   823,   924, //  -40..-31
     1036,  1163,  1305,  1464,  1642,  1843,  2068,  2320,  2603,  2920, //  -30..-21
     3277,  3677,  4125,  4629,  5193,  5827,  6538,  7336,  8231,  9235, //  -20..-11
    10362, 11627, 13045, 14637, 16423, 18427, 20675, 23198, 26029, 29205, //  -10..-1
    32768,                                                                 //    0 dB
];

#[inline(always)]
fn volume_to_q15(vol: Option<Volume>) -> i32 {
    match vol {
        Some(Volume::Muted) => 0,
        Some(Volume::DeciBel(db)) => {
            if db >= 0.0 {
                32768
            } else if db <= -100.0 {
                0
            } else {
                let idx = (db + 100.0 + 0.5) as usize;
                DB_TO_Q15[idx.min(100)] as i32
            }
        }
        None => 32768,
    }
}

#[embassy_executor::main]
async fn main(_spawner: Spawner) {
    let p = embassy_rp::init(Default::default());

    // INMP441 L/R -> GP2 (0 V = Left channel)
    let _lr = Output::new(p.PIN_2, Level::Low);

    // PIO0 SM0: Philips I2S 32-bit stereo master receiver (64 SCK/frame)
    //   IN_PIN    = GP4 (SD)
    //   SIDESET 0 = GP5 (SCK)
    //   SIDESET 1 = GP6 (WS, strictly SCK + 1)
    let Pio {
        mut common,
        mut sm0,
        ..
    } = Pio::new(p.PIO0, Irqs);

    let prg = embassy_rp::pio::program::pio_asm!(
        ".side_set 2",
        ".wrap_target",
        "    in pins, 1          side 0b01", // L1  high -> samples R[0], pushes Right 32-bit word
        "    set x, 29           side 0b00", // L2  low
        "left_loop:",
        "    in pins, 1          side 0b01", // L2..L31 high -> samples L[31..2]
        "    jmp x-- left_loop   side 0b00", // L3..L32 low
        "    in pins, 1          side 0b01", // L32 high -> samples L[1]
        "    set x, 29           side 0b10", // R1  low  -> WS rises 0 -> 1
        "    in pins, 1          side 0b11", // R1  high -> samples L[0], pushes Left 32-bit word
        "    nop                 side 0b10", // R2  low
        "right_loop:",
        "    in pins, 1          side 0b11", // R2..R31 high -> samples R[31..2]
        "    jmp x-- right_loop  side 0b10", // R3..R32 low
        "    in pins, 1          side 0b11", // R32 high -> samples R[1]
        "    nop                 side 0b00", // L1  low  -> WS falls 1 -> 0
        ".wrap",
    );
    let loaded = common.load_program(&prg.program);

    let mut pin_sd = common.make_pio_pin(p.PIN_4);
    pin_sd.set_pull(Pull::Down);
    let pin_sck = common.make_pio_pin(p.PIN_5);
    let pin_ws = common.make_pio_pin(p.PIN_6);

    let mut pio_cfg = PioConfig::default();
    pio_cfg.use_program(&loaded, &[&pin_sck, &pin_ws]);
    pio_cfg.set_in_pins(&[&pin_sd]);
    pio_cfg.shift_in = ShiftConfig {
        threshold: 32,
        direction: ShiftDirection::Left,
        auto_fill: true,
    };
    pio_cfg.fifo_join = FifoJoin::RxOnly;
    pio_cfg.clock_divider_x256 = calculate_pio_clock_divider_x256(SAMPLE_RATE_HZ * 64 * 2);

    sm0.set_config(&pio_cfg);
    sm0.set_pin_dirs(Direction::In, &[&pin_sd]);
    sm0.set_pin_dirs(Direction::Out, &[&pin_sck, &pin_ws]);
    sm0.set_enable(true);

    let mut dma = DmaChannel::new(p.DMA_CH0, Irqs);

    // USB UAC 1.0 Microphone (48 kHz / 24-bit mono + Mute/Volume Feature Unit)
    let driver = Driver::new(p.USB, Irqs);
    let mut config = Config::new(0xCAFE, 0x4016);
    config.manufacturer = Some("DIY Audio");
    config.product = Some("Memic v0.7");
    config.serial_number = Some(uid_hex());
    config.max_power = 100;
    config.max_packet_size_0 = 64;

    let mut config_descriptor = [0u8; 256];
    let mut bos_descriptor = [0u8; 64];
    let mut control_buf = [0u8; 64];
    let mut state = State::new();

    let mut builder = Builder::new(
        driver,
        config,
        &mut config_descriptor,
        &mut bos_descriptor,
        &mut [],
        &mut control_buf,
    );

    let mut uac_config = source::Config::new(&RATES, WIDTH, &CHANNELS);
    let controls = FeatureUnitControls::MUTE | FeatureUnitControls::VOLUME;
    // Master + 1 audio channel
    let _ = uac_config.feature_unit.push(controls);
    let _ = uac_config.feature_unit.push(controls);
    uac_config.buffers = 2;

    let AudioSource {
        mut stream,
        control_monitor,
    } = AudioSource::new(&mut builder, &mut state, uac_config);

    let mut usb = builder.build();

    let mic_fut = async {
        let mut dma_buf = [0u32; DMA_WORDS];
        let mut packet = [0u8; PACKET_LEN];
        loop {
            stream.wait_enabled().await;
            loop {
                sm0.rx().dma_pull(&mut dma, &mut dma_buf, false).await;

                let gain_q15 = volume_to_q15(control_monitor.volume(Channel::LeftFront));
                for i in 0..SAMPLES_PER_PKT {
                    // Odd indices are Left channel (WS = 0)
                    let s24 = (dma_buf[i * 2 + 1] as i32) >> 8;
                    let scaled = if gain_q15 == 32768 {
                        s24
                    } else if gain_q15 == 0 {
                        0
                    } else {
                        ((s24 as i64 * gain_q15 as i64) >> 15) as i32
                    };
                    let b = scaled.to_le_bytes();
                    let off = i * 3;
                    packet[off] = b[0];
                    packet[off + 1] = b[1];
                    packet[off + 2] = b[2];
                }

                if stream.write_transfer(&packet, false).await.is_err() {
                    break;
                }
            }
        }
    };

    join(usb.run(), mic_fut).await;
}