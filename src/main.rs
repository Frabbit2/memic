#![no_std]
#![no_main]

use embassy_executor::Spawner;
use embassy_futures::join::join;
use embassy_rp::bind_interrupts;
use embassy_rp::gpio::{Input, Pull};
use embassy_rp::peripherals::USB;
use embassy_rp::uid::uid_hex;
use embassy_rp::usb::{Driver, InterruptHandler as UsbIrq};
use embassy_time::{Duration, Timer};
use embassy_usb::class::uac::device::source::{self, AudioSource, State};
use embassy_usb::class::uac::device::{Channel, SampleWidth};
use embassy_usb::driver::{Endpoint as _, EndpointIn as _};
use embassy_usb::{Builder, Config};
use panic_halt as _;

bind_interrupts!(struct Irqs {
    USBCTRL_IRQ => UsbIrq<USB>;
});

const SAMPLE_RATE_HZ: u32 = 48_000;
const RATES: [u32; 1] = [SAMPLE_RATE_HZ];
const CHANNELS: [Channel; 1] = [Channel::LeftFront];
const WIDTH: SampleWidth = SampleWidth::Width3Byte;
const SAMPLES_PER_PKT: usize = SAMPLE_RATE_HZ as usize / 1000; // 48
const PACKET_LEN: usize = SAMPLES_PER_PKT * (WIDTH as usize);  // 144 bytes

#[embassy_executor::main]
async fn main(_spawner: Spawner) {
    let p = embassy_rp::init(Default::default());

    // Pure GPIO diagnostic (NO PIO): GP4 with Pull::Up
    let gp4 = Input::new(p.PIN_4, Pull::Up);

    let driver = Driver::new(p.USB, Irqs);
    let mut config = Config::new(0xCAFE, 0x401A);
    config.manufacturer = Some("DIY Audio");
    config.product = Some("Memic GP4 Test");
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

    let uac_config = source::Config::new(&RATES, WIDTH, &CHANNELS);
    let AudioSource { mut stream, .. } = AudioSource::new(&mut builder, &mut state, uac_config);

    let mut usb = builder.build();

    let mic_fut = async {
        let mut packet = [0u8; PACKET_LEN];
        let mut phase: usize = 0;
        loop {
            stream.wait_enabled().await;
            loop {
                let is_low = gp4.is_low();
                for i in 0..SAMPLES_PER_PKT {
                    let s24 = if is_low {
                        // -30 dB 1 kHz = GP4 is LOW (shorted to GND)
                        let v = if phase < 24 { 260_000i32 } else { -260_000i32 };
                        phase = (phase + 1) % 48;
                        v
                    } else {
                        // -15 dB 2 kHz = GP4 is HIGH (floating / Pull::Up)
                        let v = if phase < 12 { 1_450_000i32 } else { -1_450_000i32 };
                        phase = (phase + 1) % 24;
                        v
                    };
                    let b = s24.to_le_bytes();
                    let off = i * 3;
                    packet[off] = b[0];
                    packet[off + 1] = b[1];
                    packet[off + 2] = b[2];
                }
                if stream.write_transfer(&packet, false).await.is_err() {
                    break;
                }
                Timer::after(Duration::from_micros(900)).await;
            }
        }
    };

    join(usb.run(), mic_fut).await;
}