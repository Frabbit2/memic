#![no_std]
#![no_main]

use core::cell::RefCell;

use embassy_executor::Spawner;
use embassy_futures::join::join3;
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
use embassy_sync::blocking_mutex::Mutex;
use embassy_sync::blocking_mutex::raw::NoopRawMutex;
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
const SAMPLES_NOMINAL: usize = SAMPLE_RATE_HZ as usize / 1000; // 48
const SAMPLES_MAX: usize = SAMPLES_NOMINAL + 1;                // 49 (UAC1 async slack)
const MAX_PACKET_LEN: usize = SAMPLES_MAX * (WIDTH as usize);  // 147 bytes
const DMA_WORDS: usize = SAMPLES_NOMINAL * 2;                  // 96 words (48 L+R pairs)

const RING_CAP: usize = 1024; // ~21 ms ring buffer (power of 2)
const RING_MASK: usize = RING_CAP - 1;
const RING_TARGET: usize = 256; // ~5.3 ms target fill

const S24_MIN: i64 = -(1 << 23);
const S24_MAX: i64 = (1 << 23) - 1;

// Exact linear gain in Q15 (32768 = 0 dB) for -10.0..=+40.0 dB in 0.5 dB steps (101 entries)
#[rustfmt::skip]
const DB_TO_Q15_HALF_DB: [i32; 101] = [
      10362,   10976,   11627,   12315,   13045,   13818,   14637,   15504,       16423,   17396,   18427,   19519,   20675,   21900,   23198,   24573,       26029,   27571,   29205,   30935,   32768,   34710,   36766,   38945,       41252,   43697,   46286,   49029,   51934,   55011,   58271,   61723,       65381,   69255,   73358,   77705,   82309,   87187,   92353,   97825,      103622,  109761,  116265,  123154,  130452,  138182,  146369,  155042,      164229,  173960,  184268,  195187,  206752,  219003,  231980,  245725,      260285,  275708,  292045,  309350,  327680,  347096,  367663,  389448,      412525,  436968,  462860,  490286,  519338,  550111,  582707,  617234,      653808,  692548,  733584,  777052,  823095,  871866,  923528,  978250,     1036215, 1097615, 1162653, 1231544, 1304518, 1381815, 1463693, 1550422,     1642290, 1739602, 1842680, 1951866, 2067521, 2190029, 2319797, 2457253,     2602855, 2757084, 2920451, 3093499, 3276800,
];

struct RingBuf {
    data: [i32; RING_CAP],
    r: usize,
    w: usize,
}

impl RingBuf {
    const fn new() -> Self {
        Self {
            data: [0; RING_CAP],
            r: 0,
            w: 0,
        }
    }

    #[inline(always)]
    fn len(&self) -> usize {
        self.w.wrapping_sub(self.r)
    }

    #[inline(always)]
    fn clear(&mut self) {
        self.r = 0;
        self.w = 0;
    }

    #[inline(always)]
    fn push(&mut self, s: i32) {
        if self.len() >= RING_CAP {
            self.r = self.r.wrapping_add(1);
        }
        self.data[self.w & RING_MASK] = s;
        self.w = self.w.wrapping_add(1);
    }

    #[inline(always)]
    fn pop(&mut self) -> i32 {
        if self.len() == 0 {
            return 0;
        }
        let s = self.data[self.r & RING_MASK];
        self.r = self.r.wrapping_add(1);
        s
    }
}

#[inline(always)]
fn volume_to_q15(vol: Option<Volume>) -> i32 {
    match vol {
        Some(Volume::Muted) => 0,
        Some(Volume::DeciBel(db)) => {
            if db <= -10.0 {
                DB_TO_Q15_HALF_DB[0]
            } else if db >= 40.0 {
                DB_TO_Q15_HALF_DB[100]
            } else {
                let idx = ((db + 10.0) * 2.0 + 0.5) as usize;
                DB_TO_Q15_HALF_DB[idx.min(100)]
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

    sm0.restart();
    sm0.set_enable(true);

    let mut dma = DmaChannel::new(p.DMA_CH0, Irqs);

    // USB UAC 1.0 Microphone (48 kHz / 24-bit mono, -10..+40 dB, 0.5 dB step = 100 Windows ticks, default 0 dB)
    let driver = Driver::new(p.USB, Irqs);
    let mut config = Config::new(0xCAFE, 0x4022);
    config.manufacturer = Some("DIY Audio");
    config.product = Some("Memic v0.9.1");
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
    let ring: Mutex<NoopRawMutex, RefCell<RingBuf>> = Mutex::new(RefCell::new(RingBuf::new()));

    // Task 1: continuous DMA capture -> ring buffer (never blocked by USB)
    let dma_fut = async {
        let mut dma_buf = [0u32; DMA_WORDS];
        loop {
            sm0.rx().dma_pull(&mut dma, &mut dma_buf, false).await;
            ring.lock(|r| {
                let mut r = r.borrow_mut();
                for i in 0..SAMPLES_NOMINAL {
                    let s24 = ((dma_buf[i * 2] << 1) as i32) >> 8;
                    r.push(s24);
                }
            });
        }
    };

    // Task 2: USB isochronous TX <- ring buffer (adaptive 47/48/49 samples for clock drift)
    let usb_tx_fut = async {
        let mut packet = [0u8; MAX_PACKET_LEN];
        loop {
            stream.wait_enabled().await;
            ring.lock(|r| r.borrow_mut().clear());
            let mut primed = false;
            loop {
                let gain_q15 = volume_to_q15(control_monitor.volume(Channel::LeftFront));
                let n_samples = ring.lock(|r| {
                    let mut r = r.borrow_mut();
                    let avail = r.len();
                    if !primed {
                        if avail >= RING_TARGET {
                            primed = true;
                        } else {
                            for b in &mut packet[..SAMPLES_NOMINAL * 3] {
                                *b = 0;
                            }
                            return SAMPLES_NOMINAL;
                        }
                    }

                    let count = if avail > RING_TARGET + 96 {
                        SAMPLES_NOMINAL + 1
                    } else if avail < RING_TARGET.saturating_sub(96) {
                        SAMPLES_NOMINAL - 1
                    } else {
                        SAMPLES_NOMINAL
                    };

                    for i in 0..count {
                        let s24 = r.pop();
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
                    count
                });

                if stream.write_transfer(&packet[..n_samples * 3], false).await.is_err() {
                    break;
                }
            }
        }
    };

    join3(usb.run(), dma_fut, usb_tx_fut).await;
}