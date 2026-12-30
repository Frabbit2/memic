#![no_std]
#![no_main]

use core::sync::atomic::{AtomicUsize, Ordering};
#[cfg(feature = "led")]
use core::sync::atomic::AtomicBool;

use embassy_executor::Spawner;
#[cfg(not(feature = "led"))]
use embassy_futures::join::join;
#[cfg(feature = "led")]
use embassy_futures::join::join3;
use embassy_rp::bind_interrupts;
#[cfg(feature = "led")]
use embassy_rp::dma;
use embassy_rp::gpio::{Level, Output, Pull};
use embassy_rp::multicore::{Stack, spawn_core1};
use embassy_rp::peripherals::{PIO0, USB};
#[cfg(feature = "led")]
use embassy_rp::peripherals::{DMA_CH0, PIO1};
use embassy_rp::pio::{
    Config as PioConfig, Direction, FifoJoin, InterruptHandler as PioIrq, Pio, ShiftConfig,
    ShiftDirection,
};
use embassy_rp::pio_programs::clock_divider::calculate_pio_clock_divider_x256;
#[cfg(feature = "led")]
use embassy_rp::pio_programs::ws2812::{PioWs2812, PioWs2812Program};
use embassy_rp::uid::uid_hex;
use embassy_rp::usb::{Driver, InterruptHandler as UsbIrq};
#[cfg(feature = "led")]
use embassy_time::Timer;
use embassy_usb::class::uac::device::source::{self, AudioSource, FeatureUnitControls, State};
use embassy_usb::class::uac::device::{Channel, SampleWidth, Volume};
use embassy_usb::driver::{Endpoint as _, EndpointIn as _};
use embassy_usb::{Builder, Config};
use panic_halt as _;
#[cfg(feature = "led")]
use smart_leds::RGB8;

#[cfg(not(feature = "led"))]
bind_interrupts!(struct Irqs {
    USBCTRL_IRQ => UsbIrq<USB>;
    PIO0_IRQ_0  => PioIrq<PIO0>;
});

#[cfg(feature = "led")]
bind_interrupts!(struct Irqs {
    USBCTRL_IRQ => UsbIrq<USB>;
    PIO0_IRQ_0  => PioIrq<PIO0>;
    PIO1_IRQ_0  => PioIrq<PIO1>;
    DMA_IRQ_0   => dma::InterruptHandler<DMA_CH0>;
});

const SAMPLE_RATE_HZ: u32 = 48_000;
const RATES: [u32; 1] = [SAMPLE_RATE_HZ];
const CHANNELS: [Channel; 1] = [Channel::LeftFront];
const WIDTH: SampleWidth = SampleWidth::Width3Byte;
const SAMPLES_NOMINAL: usize = SAMPLE_RATE_HZ as usize / 1000;
const SAMPLES_MAX: usize = SAMPLES_NOMINAL + 1;
const MAX_PACKET_LEN: usize = SAMPLES_MAX * (WIDTH as usize);

const RING_CAP: usize = 4096; // ~85.3 ms (prevents overflow during USB host stalls)
const RING_MASK: usize = RING_CAP - 1;
const RING_TARGET: usize = 720; // 15 ms target fill (low latency + solid jitter cushion)
const DRIFT_BAND: usize = 96;   // +/- 2 ms tight hysteresis band
const FADE_SAMPLES: u32 = 480;  // 10 ms linear fade-in

const S24_MIN: i64 = -(1 << 23);
const S24_MAX: i64 = (1 << 23) - 1;

static mut CORE1_STACK: Stack<2048> = Stack::new();
static mut RING_DATA: [i32; RING_CAP] = [0; RING_CAP];
static RING_W: AtomicUsize = AtomicUsize::new(0);
static RING_R: AtomicUsize = AtomicUsize::new(0);
#[cfg(feature = "led")]
static IS_RECORDING: AtomicBool = AtomicBool::new(false);
#[cfg(feature = "led")]
static IS_MUTED: AtomicBool = AtomicBool::new(false);

// Exact linear gain in Q15 (32768 = 0 dB) for -8.0..=+32.0 dB in 0.5 dB steps (81 entries)
#[rustfmt::skip]
const DB_TO_Q15_HALF_DB: [i32; 81] = [
      13045,   13818,   14637,   15504,   16423,   17396,   18427,   19519,
      20675,   21900,   23198,   24573,   26029,   27571,   29205,   30935,
      32768,   34710,   36766,   38945,   41252,   43697,   46286,   49029,
      51934,   55011,   58271,   61723,   65381,   69255,   73358,   77705,
      82309,   87187,   92353,   97825,  103622,  109761,  116265,  123154,
     130452,  138182,  146369,  155042,  164229,  173960,  184268,  195187,
     206752,  219003,  231980,  245725,  260285,  275708,  292045,  309350,
     327680,  347096,  367663,  389448,  412525,  436968,  462860,  490286,
     519338,  550111,  582707,  617234,  653808,  692548,  733584,  777052,
     823095,  871866,  923528,  978250, 1036215, 1097615, 1162653, 1231544,
    1304518,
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

    // PIO0 SM0: Philips I2S 32-bit stereo master receiver (64 SCK/frame)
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

    // Core 1 dedicated to zero-gap PIO RX reading
    spawn_core1(
        p.CORE1,
        unsafe { &mut *core::ptr::addr_of_mut!(CORE1_STACK) },
        move || {
            let rx = sm0.rx();
            loop {
                while rx.empty() {}
                let left = rx.pull();
                while rx.empty() {}
                let _right = rx.pull();

                let s24 = ((left << 1) as i32) >> 8;

                let w = RING_W.load(Ordering::Relaxed);
                let r = RING_R.load(Ordering::Acquire);
                if w.wrapping_sub(r) < RING_CAP {
                    unsafe {
                        let ptr = core::ptr::addr_of_mut!(RING_DATA) as *mut i32;
                        ptr.add(w & RING_MASK).write(s24);
                    }
                    RING_W.store(w.wrapping_add(1), Ordering::Release);
                }
            }
        },
    );

    #[cfg(feature = "led")]
    let mut ws2812 = {
        let Pio {
            common: mut led_common,
            sm0: led_sm0,
            ..
        } = Pio::new(p.PIO1, Irqs);
        let ws_prog = PioWs2812Program::new(&mut led_common);
        PioWs2812::new(&mut led_common, led_sm0, p.PIN_16, p.DMA_CH0, Irqs, &ws_prog)
    };

    // Core 0: USB UAC 1.0 Microphone (48 kHz / 24-bit mono, -10..+40 dB, 0.5 dB step, default 0 dB)
    let driver = Driver::new(p.USB, Irqs);
    #[cfg(not(feature = "led"))]
    let mut config = Config::new(0xCAFE, 0x4030);
    #[cfg(feature = "led")]
    let mut config = Config::new(0xCAFE, 0x4031);
    config.manufacturer = Some("DIY Audio");
    #[cfg(not(feature = "led"))]
    {
        config.product = Some("Memic v1.0.0");
    }
    #[cfg(feature = "led")]
    {
        config.product = Some("Memic v1.0.0 LED");
    }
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
    // ch 0 (Master) exposes MUTE|VOLUME; ch 1 MUST exist (len == channels + 1) but stay empty so gain isn't doubled.
    let _ = uac_config.feature_unit.push(controls);
    let _ = uac_config.feature_unit.push(FeatureUnitControls::empty());
    uac_config.buffers = 2;

    let AudioSource {
        mut stream,
        control_monitor,
    } = AudioSource::new(&mut builder, &mut state, uac_config);

    let mut usb = builder.build();

    let usb_tx_fut = async {
        let mut packet = [0u8; MAX_PACKET_LEN];
        loop {
            #[cfg(feature = "led")]
            IS_RECORDING.store(false, Ordering::Relaxed);
            stream.wait_enabled().await;
            #[cfg(feature = "led")]
            IS_RECORDING.store(true, Ordering::Relaxed);

            RING_R.store(RING_W.load(Ordering::Acquire), Ordering::Release);
            let mut primed = false;
            let mut fade_idx: u32 = 0;
            let mut last_s24: i32 = 0;

            loop {
                let vol = control_monitor.volume(Channel::LeftFront);
                let gain_q15 = volume_to_q15(vol);
                #[cfg(feature = "led")]
                IS_MUTED.store(matches!(vol, Some(Volume::Muted)), Ordering::Relaxed);

                let w = RING_W.load(Ordering::Acquire);
                let mut r = RING_R.load(Ordering::Relaxed);
                let avail = w.wrapping_sub(r);

                let n_samples = if !primed {
                    if avail >= RING_TARGET {
                        primed = true;
                        SAMPLES_NOMINAL
                    } else {
                        for b in &mut packet[..SAMPLES_NOMINAL * 3] {
                            *b = 0;
                        }
                        SAMPLES_NOMINAL
                    }
                } else if avail > RING_TARGET + DRIFT_BAND {
                    SAMPLES_NOMINAL + 1
                } else if avail < RING_TARGET.saturating_sub(DRIFT_BAND) {
                    SAMPLES_NOMINAL - 1
                } else {
                    SAMPLES_NOMINAL
                };

                if primed {
                    for i in 0..n_samples {
                        let s24 = if w.wrapping_sub(r) > 0 {
                            let s = unsafe {
                                let ptr = core::ptr::addr_of!(RING_DATA) as *const i32;
                                ptr.add(r & RING_MASK).read()
                            };
                            r = r.wrapping_add(1);
                            last_s24 = s;
                            s
                        } else {
                            // Soft hold + decay on rare underrun instead of hard jump to 0 (no click/pop)
                            last_s24 -= last_s24 >> 5;
                            last_s24
                        };

                        let mut scaled = if gain_q15 == 32768 {
                            s24
                        } else if gain_q15 == 0 {
                            0
                        } else {
                            ((s24 as i64 * gain_q15 as i64) >> 15).clamp(S24_MIN, S24_MAX) as i32
                        };

                        if fade_idx < FADE_SAMPLES {
                            scaled = ((scaled as i64 * fade_idx as i64) / FADE_SAMPLES as i64) as i32;
                            fade_idx += 1;
                        }

                        let b = scaled.to_le_bytes();
                        let off = i * 3;
                        packet[off] = b[0];
                        packet[off + 1] = b[1];
                        packet[off + 2] = b[2];
                    }
                    RING_R.store(r, Ordering::Release);
                }

                if stream.write_transfer(&packet[..n_samples * 3], false).await.is_err() {
                    break;
                }
            }
        }
    };

    #[cfg(not(feature = "led"))]
    join(usb.run(), usb_tx_fut).await;

    #[cfg(feature = "led")]
    {
        let led_fut = async {
            let mut step: u8 = 0;
            loop {
                let tri = if step < 128 { step } else { 255 - step };
                let level = 2 + (tri / 12);
                let color = if IS_MUTED.load(Ordering::Relaxed) {
                    RGB8::new(level, 0, 0)
                } else if IS_RECORDING.load(Ordering::Relaxed) {
                    RGB8::new(0, level, level / 4)
                } else {
                    RGB8::new(0, level / 3, level)
                };
                ws2812.write_slice(&[color]).await;
                step = step.wrapping_add(3);
                Timer::after_millis(30).await;
            }
        };
        join3(usb.run(), usb_tx_fut, led_fut).await;
    }
}