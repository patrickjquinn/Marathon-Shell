//! marathon-toh-template: the handler for The Other Half devkit's template
//! cover (vendor 0x0000, product 0x0001). It borrows the bus from
//! marathon-tohd, lets the cover raise INT, and offers the firmware's
//! commands as `org.marathonos.Toh.Template1`. An INT from the cover becomes
//! an `Event` signal, and the event is cleared. marathon-tohd starts it
//! while the cover is attached and stops it when the cover leaves.

use std::fs::File;
use std::process::ExitCode;
use std::sync::Mutex;

use futures_lite::StreamExt;
use marathon_tohd::bus::I2c;
use marathon_tohd::mailbox::{self, Mailbox};
use zbus::object_server::SignalEmitter;
use zbus::{fdo, interface, proxy, OwnedFd};

const NAME: &str = "org.marathonos.Toh.Template";
const OBJECT: &str = "/org/marathonos/Toh/Template";

#[allow(clippy::print_stderr, reason = "journald collects stderr")]
fn log(message: &str) {
    eprintln!("marathon-toh-template: {message}");
}

#[proxy(
    interface = "org.marathonos.Toh1",
    default_service = "org.marathonos.Toh",
    default_path = "/org/marathonos/Toh"
)]
trait Toh {
    fn borrow_bus(&self) -> zbus::Result<OwnedFd>;
    #[zbus(signal)]
    fn interrupt(&self) -> zbus::Result<()>;
}

struct Template(Mutex<Mailbox<I2c>>);

impl Template {
    fn run<T>(
        &self,
        f: impl FnOnce(&mut Mailbox<I2c>) -> Result<T, mailbox::Error>,
    ) -> fdo::Result<T> {
        let mut m = self
            .0
            .lock()
            .map_err(|e| fdo::Error::Failed(e.to_string()))?;
        f(&mut m).map_err(|e| fdo::Error::Failed(e.to_string()))
    }

    /// The pending event, cleared, or 0.
    fn take_event(&self) -> fdo::Result<u8> {
        self.run(|m| {
            let event = m.status()?.event;
            if event != 0 {
                m.ack()?;
            }
            Ok(event)
        })
    }
}

#[interface(name = "org.marathonos.Toh.Template1")]
impl Template {
    /// The firmware's protocol version, name and version.
    fn info(&self) -> fdo::Result<(u8, String, u8, u8)> {
        let i = self.run(Mailbox::info)?;
        Ok((i.protocol, i.firmware, i.version.0, i.version.1))
    }

    /// The button, the phone's 5 V as the cover sees it, and its uptime.
    fn read_inputs(&self) -> fdo::Result<(bool, bool, u32)> {
        let i = self.run(Mailbox::inputs)?;
        Ok((i.button, i.phone_5v, i.uptime_ms))
    }

    fn led(&self) -> fdo::Result<bool> {
        self.run(|m| m.led(None))
    }

    fn set_led(&self, on: bool) -> fdo::Result<bool> {
        self.run(|m| m.led(Some(on)))
    }

    #[allow(
        clippy::needless_pass_by_value,
        reason = "zbus hands arguments over owned"
    )]
    fn echo(&self, data: Vec<u8>) -> fdo::Result<Vec<u8>> {
        self.run(|m| m.echo(&data))
    }

    /// Something happened on the cover; 1 is its button.
    #[zbus(signal)]
    async fn event(emitter: &SignalEmitter<'_>, code: u8) -> zbus::Result<()>;
}

async fn serve() -> Result<(), Box<dyn std::error::Error>> {
    let conn = zbus::Connection::system().await?;
    let toh = TohProxy::new(&conn).await?;
    let mut interrupts = toh.receive_interrupt().await?;
    let fd = std::os::fd::OwnedFd::from(toh.borrow_bus().await?);
    let mut mailbox = Mailbox::new(I2c::new(File::from(fd)));
    if let Err(e) = mailbox.allow_int(true) {
        log(&format!("INT not allowed, events wait for a call: {e}"));
    }
    conn.object_server()
        .at(OBJECT, Template(Mutex::new(mailbox)))
        .await?;
    conn.request_name(NAME).await?;
    let iface = conn
        .object_server()
        .interface::<_, Template>(OBJECT)
        .await?;
    // A press before INT was allowed is pending already.
    loop {
        let event = iface.get().await.take_event()?;
        if event != 0 {
            Template::event(iface.signal_emitter(), event).await?;
        }
        if interrupts.next().await.is_none() {
            return Ok(());
        }
    }
}

fn main() -> ExitCode {
    if let Err(e) = zbus::block_on(serve()) {
        log(&e.to_string());
    }
    ExitCode::FAILURE
}
