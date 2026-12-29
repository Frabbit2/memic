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

const S24_MIN: i64 = -(1 << 23);
const S24_MAX: i64 = (1 << 23) - 1;

#[rustfmt::skip]
const DB_TO_Q15_HALF_DB: [i32; 81] = [
      13045,   13818,   14637,   15504,   16423,   17396,   18427,   19519,       20675,   21900,   23198,   24573,   26029,   27571,   29205,   30935,       32768,   34710,   36766,   38945,   41252,   43697,   46286,   49029,       51934,   55011,   58271,   61723,   65381,   69255,   73358,   77705,       82309,   87187,   92353,   97825,  103622,  109761,  116265,  123154,      130452,  138182,  146369,  155042,  164229,  173960,  184268,  195187,      206752,  219003,  231980,  245725,  260285,  275708,  292045,  309350,      327680,  347096,  367663,  389448,  412525,  436968,  462860,  490286,      519338,  550111,  582707,  617234,  653808,  692548,  733584,  777052,      823095,  871866,  923528,  978250, 1036215, 1097615, 1162653, 1231544,     1304518,
];

#[inline(always)]
fn volume_to_q15(vol: Option<Volume>) -> i32 {
    match vol {
        Some(Volume::Muted) => 0,
        Some(Volume::DeciBel(db)) => {
            if db <= -8.0 {
                DB_TO_Q15_HALF_DB[0]
            } else if db >= 32.0 {
                DB_TO_Q15_HALF_DB[80]
            } else {
                let idx = ((db + 8.0) * 2.0 + 0.5) as usize;
                DB_TO_Q15_HALF_DB[idx.min(80)]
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

    let Pio {
        mut common,
        mut sm0,
        ..
    } = Pio::new(p.PIO0, Irqs);

    let prg = embassy_rp::pio::program::pio_asm!(
        ".side_set 2",
        ".wrap_target",
        "    in pins, 1          side 0b01",
        "    set x, 29           side 0b00",
        "left_loop:",
        "    in pins, 1          side 0b01",
        "    jmp x-- left_loop   side 0b00",
        "    in pins, 1          side 0b01",
        "    set x, 29           side 0b10",
        "    in pins, 1          side 0b11",
        "    nop                 side 0b10",
        "right_loop:",
        "    in pins, 1          side 0b11",
        "    jmp x-- right_loop  side 0b10",
        "    in pins, 1          side 0b11",
        "    nop                 side 0b00",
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

    let mut dma = DmaChannel::new(p.DMA_CH0, Irqs);

    let driver = Driver::new(p.USB, Irqs);
    let mut config = Config::new(0xCAFE, 0x4018);
    config.manufacturer = Some("DIY Audio");
    config.product = Some("Memic v0.7.2");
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
        let mut tone_phase: usize = 0;
        loop {
            sm0.set_enable(false);
            stream.wait_enabled().await;
            sm0.restart();
            sm0.set_enable(true);
            loop {
                sm0.rx().dma_pull(&mut dma, &mut dma_buf, false).await;

                // Diagnostic: auto-pick whichever slot (even or odd) actually has data
                let mut even_nz = 0u32;
                let mut odd_nz = 0u32;
                for i in 0..SAMPLES_PER_PKT {
                    if dma_buf[i * 2] != 0 { even_nz += 1; }
                    if dma_buf[i * 2 + 1] != 0 { odd_nz += 1; }
                }

                let gain_q15 = volume_to_q15(control_monitor.volume(Channel::LeftFront));
                let all_zero = (even_nz + odd_nz) == 0;
                let use_odd = odd_nz > even_nz;

                for i in 0..SAMPLES_PER_PKT {
                    let s24 = if all_zero {
                        // Emit quiet 1 kHz diagnostic square (-30 dB) when GP4 reads pure zeros
                        let v = if tone_phase < 24 { 260_000i32 } else { -260_000i32 };
                        tone_phase = (tone_phase + 1) % 48;
                        v
                    } else {
                        let raw = if use_odd { dma_buf[i * 2 + 1] } else { dma_buf[i * 2] };
                        ((raw << 1) as i32) >> 8
                    };

                    let scaled = if gain_q15 == 32768 {
                        s24
                    } else if gain_q15 == 0 {
                        0
                    } else {
                        ((s24 as i64 * gain_q15 as i64) >> 15).clamp(S24_MIN, S24_MAX) as i32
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