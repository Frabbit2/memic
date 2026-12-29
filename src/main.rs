#![no_std]
#![no_main]

use embassy_executor::Spawner;
use embassy_futures::join::join;
use embassy_rp::bind_interrupts;
use embassy_rp::peripherals::USB;
use embassy_rp::uid::uid_hex;
use embassy_rp::usb::{Driver, InterruptHandler};
use embassy_usb::class::uac::device::source::{self, AudioSource, State};
use embassy_usb::class::uac::device::{Channel, SampleWidth};
use embassy_usb::driver::{Endpoint as _, EndpointIn as _};
use embassy_usb::{Builder, Config};
use panic_halt as _;

bind_interrupts!(struct Irqs {
    USBCTRL_IRQ => InterruptHandler<USB>;
});

const SAMPLE_RATE_HZ: u32 = 48_000;
const RATES: [u32; 1] = [SAMPLE_RATE_HZ];
const CHANNELS: [Channel; 1] = [Channel::LeftFront];
const WIDTH: SampleWidth = SampleWidth::Width3Byte;
// 48 samples/ms * 3 bytes/sample = 144 bytes/packet
const PACKET_LEN: usize = (SAMPLE_RATE_HZ as usize / 1000) * (WIDTH as usize);

#[embassy_executor::main(executor = "embassy_rp::executor::Executor", entry = "cortex_m_rt::entry")]
async fn main(_spawner: Spawner) {
    let p = embassy_rp::init(Default::default());
    let driver = Driver::new(p.USB, Irqs);

    let mut config = Config::new(0xCAFE, 0x4015);
    config.manufacturer = Some("DIY Audio");
    config.product = Some("Memic v0.6");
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
        let silence = [0u8; PACKET_LEN];
        loop {
            stream.wait_enabled().await;
            loop {
                if stream.write_transfer(&silence, false).await.is_err() {
                    break;
                }
            }
        }
    };

    join(usb.run(), mic_fut).await;
}