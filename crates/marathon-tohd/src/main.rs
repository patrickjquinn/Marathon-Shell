//! marathon-tohd: The Other Half, the Jolla Phone (2026)'s back covers. It
//! sleeps on the INT line's edges. A cover pulls INT low when it is
//! attached: the daemon reads its ID resistor, powers it, reads its JTOH
//! descriptor, publishes it as `org.marathonos.Toh1` and starts the
//! cover's handler (`tohs/<vendor>/<product>/handler.toml`), which borrows
//! the bus. A cover whose descriptor can't be read is published as attached
//! but not present, with its power off. INT rising while the ID resistor is
//! still there is the cover's interrupt; with the resistor gone the cover
//! has left, and its power and handler go with it.

use std::error::Error;
use std::fs::{self, OpenOptions};
use std::io;
use std::path::PathBuf;
use std::process::ExitCode;
use std::time::Duration;

use async_io::Timer;
use futures_lite::future;
use gpiocdev::async_io::AsyncRequest;
use gpiocdev::line::{EdgeDetection, Value};
use gpiocdev::Request;
use marathon_tohd::bus::{Bus, I2c};
use marathon_tohd::descriptor::{self, Descriptor};
use marathon_tohd::{light, BUS_NAME, PATH};
use zbus::message::Header;
use zbus::object_server::{InterfaceRef, SignalEmitter};
use zbus::{fdo, interface, proxy, OwnedFd, OwnedObjectPath};

type Res<T> = Result<T, Box<dyn Error>>;

const INT_LINE: &str = "TOH_INT";
const I2C_DEV: &str = "/dev/i2c-0";
const POWER: &str = "/sys/devices/platform/toh-5v-output/state";
/// The ID input: the MT6363's VIN6, sampled without its pull-up.
const ADC: (&str, &str) = ("MT6363", "in6_open_v");
const HANDLERS: &str = "/usr/share/marathon/tohs";
const MEMORY: u8 = 0x50;
/// Settled ID readings, about a second apart, taken while INT says a cover
/// is there but no ID resistor reads yet (a cover still sliding on):
/// Symbiosis's retry limit.
const ID_TRIES: u32 = 50;

#[allow(clippy::print_stderr, reason = "journald collects stderr")]
fn log(message: &str) {
    eprintln!("marathon-tohd: {message}");
}

/// The ID resistor to ground, read against the phone's pull-up of about
/// 8.9 kOhm to 1.8 V. The bands are Symbiosis's (BRINGUP.md).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Id {
    /// 6.2 kOhm: a development cover with no memory chip.
    NoMemory,
    /// 10 kOhm: 8-bit addressed memory, 256-byte blocks (24C16).
    Small,
    /// 15 kOhm: 16-bit addressed memory (24C256).
    Large,
    Unknown,
    Absent,
}

fn identify(mv: u32) -> Id {
    match mv {
        600..=799 => Id::NoMemory,
        800..=999 => Id::Small,
        1000..=1199 => Id::Large,
        1750.. => Id::Absent,
        _ => Id::Unknown,
    }
}

struct Adc {
    raw: PathBuf,
    scale: f64,
}

impl Adc {
    fn find() -> io::Result<Self> {
        let read = |p: PathBuf| fs::read_to_string(p).map(|s| s.trim().to_owned());
        for dev in fs::read_dir("/sys/bus/iio/devices")?.flatten() {
            let dev = dev.path();
            if read(dev.join("name")).ok().as_deref() != Some(ADC.0) {
                continue;
            }
            for file in fs::read_dir(&dev)?.flatten() {
                let name = file.file_name().to_string_lossy().into_owned();
                let Some(chan) = name.strip_suffix("_label") else {
                    continue;
                };
                if read(file.path()).ok().as_deref() == Some(ADC.1) {
                    let scale = read(dev.join(format!("{chan}_scale")))?;
                    return Ok(Self {
                        raw: dev.join(format!("{chan}_raw")),
                        scale: scale.parse().map_err(io::Error::other)?,
                    });
                }
            }
        }
        Err(io::Error::new(
            io::ErrorKind::NotFound,
            format!("no {} {}", ADC.0, ADC.1),
        ))
    }

    #[allow(
        clippy::cast_possible_truncation,
        clippy::cast_sign_loss,
        reason = "a 15-bit reading times a sub-millivolt scale"
    )]
    fn millivolts(&self) -> io::Result<u32> {
        let raw: f64 = fs::read_to_string(&self.raw)?
            .trim()
            .parse()
            .map_err(io::Error::other)?;
        Ok((raw * self.scale).round() as u32)
    }

    /// Five readings 100 ms apart, or `None` while they disagree (a cover
    /// still sliding onto the pads).
    async fn settled(&self) -> io::Result<Option<u32>> {
        let mut mv = [0; 5];
        for m in &mut mv {
            Timer::after(Duration::from_millis(100)).await;
            *m = self.millivolts()?;
        }
        mv.sort_unstable();
        Ok((mv[4] - mv[0] <= mv[2] / 50).then_some(mv[2]))
    }

    /// Whether the ID still reads as `id`; anything else is a cover gone.
    fn reads(&self, id: Id) -> io::Result<bool> {
        Ok(identify(self.millivolts()?) == id)
    }
}

struct Connector {
    int: AsyncRequest,
    offset: u32,
    adc: Adc,
}

impl Connector {
    fn open() -> Res<Self> {
        let line = gpiocdev::find_named_line(INT_LINE).ok_or("no TOH_INT line")?;
        let request = Request::builder()
            .with_found_line(&line)
            .with_consumer("marathon-tohd")
            .as_input()
            .with_edge_detection(EdgeDetection::BothEdges)
            .request()?;
        Ok(Self {
            int: AsyncRequest::new(request),
            offset: line.info.offset,
            adc: Adc::find()?,
        })
    }

    fn int(&self) -> Res<Value> {
        Ok(self.int.as_ref().value(self.offset)?)
    }

    /// Sleeps until INT reads `level`.
    async fn wait(&self, level: Value) -> Res<()> {
        while self.int()? != level {
            self.int.read_edge_event().await?;
        }
        Ok(())
    }
}

fn power(on: bool) -> io::Result<()> {
    fs::write(POWER, if on { "enabled" } else { "disabled" })
        .map_err(|e| io::Error::new(e.kind(), format!("{POWER}: {e}")))
}

fn open_bus() -> io::Result<fs::File> {
    OpenOptions::new().read(true).write(true).open(I2C_DEV)
}

/// The descriptor's bytes from the memory chip at 0x50.
fn read_memory(bus: &mut impl Bus, id: Id) -> Res<Vec<u8>> {
    if id == Id::Large {
        bus.write(MEMORY, &[0, 0])?;
        let need = descriptor::len(&bus.read(MEMORY, descriptor::HEADER)?)?;
        bus.write(MEMORY, &[0, 0])?;
        return Ok(bus.read(MEMORY, need)?);
    }
    // 256 bytes at each address from 0x50: 0x50-0x57 for a 24C16, to 0x5f
    // for Jolla's own covers' 4 KiB.
    let mut data = Vec::new();
    for block in MEMORY..MEMORY + 16 {
        bus.write(block, &[0])?;
        data.extend(bus.read(block, 256)?);
        if data.len() >= descriptor::len(&data)? {
            return Ok(data);
        }
    }
    Err("the descriptor runs past the memory".into())
}

/// Identifies an attached cover, with its descriptor if it could be read,
/// or `None` if it left, is not one this daemon can identify, or nothing is
/// there.
async fn attach(c: &Connector) -> Res<Option<(Id, Option<Descriptor>)>> {
    let mut tries = 0;
    let (mv, id) = loop {
        if c.int()? == Value::Active {
            return Ok(None);
        }
        let Some(mv) = c.adc.settled().await? else {
            continue;
        };
        let id = identify(mv);
        if id != Id::Absent {
            break (mv, id);
        }
        tries += 1;
        if tries == ID_TRIES {
            log(&format!("INT low but no ID resistor, ID {mv} mV"));
            return Ok(None);
        }
        Timer::after(Duration::from_millis(500)).await;
    };
    log(&format!("cover attached, ID {mv} mV: {id:?}"));
    match id {
        Id::NoMemory => Ok(Some((
            id,
            Some(Descriptor {
                leave_power_on: true,
                ..Descriptor::default()
            }),
        ))),
        Id::Unknown | Id::Absent => Ok(None),
        Id::Small | Id::Large => {
            power(true)?;
            Timer::after(Duration::from_millis(50)).await;
            let read = read_memory(&mut I2c::new(open_bus()?), id)
                .and_then(|data| Ok(descriptor::parse(&data)?));
            if !read.as_ref().is_ok_and(|d| d.leave_power_on) {
                power(false)?;
            }
            if let Err(e) = &read {
                log(&format!("no descriptor: {e}"));
            }
            Ok(Some((id, read.ok())))
        }
    }
}

/// Returns once the cover has left, signalling its interrupts until then.
async fn watch(c: &Connector, id: Id, emitter: &SignalEmitter<'_>) -> Res<()> {
    loop {
        c.wait(Value::Active).await?;
        if !c.adc.reads(id)? {
            return Ok(());
        }
        Toh::interrupt(emitter).await?;
        // Until the handler clears it, look for the cover leaving.
        loop {
            let cleared = future::or(
                async { c.wait(Value::Inactive).await.map(|()| true) },
                async {
                    Timer::after(Duration::from_millis(500)).await;
                    Ok(false)
                },
            )
            .await?;
            if cleared {
                break;
            }
            if !c.adc.reads(id)? {
                return Ok(());
            }
        }
    }
}

#[derive(serde::Deserialize)]
struct Handler {
    unit: String,
}

fn handler(d: &Descriptor) -> Option<String> {
    let path = format!(
        "{HANDLERS}/{:04x}/{:04x}/handler.toml",
        d.vendor_id, d.product_id
    );
    let text = fs::read_to_string(&path).ok()?;
    toml::from_str::<Handler>(&text)
        .map_err(|e| log(&format!("{path}: {e}")))
        .ok()
        .map(|h| h.unit)
}

#[proxy(
    interface = "org.freedesktop.systemd1.Manager",
    default_service = "org.freedesktop.systemd1",
    default_path = "/org/freedesktop/systemd1"
)]
trait Systemd {
    fn start_unit(&self, name: &str, mode: &str) -> zbus::Result<OwnedObjectPath>;
    fn stop_unit(&self, name: &str, mode: &str) -> zbus::Result<OwnedObjectPath>;
}

#[derive(Default)]
struct Toh {
    attached: bool,
    cover: Option<Descriptor>,
    handler: Option<String>,
}

impl Toh {
    fn get<T: Default>(&self, f: impl Fn(&Descriptor) -> T) -> T {
        self.cover.as_ref().map_or_default(f)
    }
}

#[interface(name = "org.marathonos.Toh1")]
impl Toh {
    /// A cover's ID resistor is on the pads, whether or not its descriptor
    /// could be read.
    #[zbus(property)]
    fn attached(&self) -> bool {
        self.attached
    }

    /// An attached cover with its descriptor.
    #[zbus(property)]
    fn present(&self) -> bool {
        self.cover.is_some()
    }

    #[zbus(property)]
    fn vendor_id(&self) -> u16 {
        self.get(|d| d.vendor_id)
    }

    #[zbus(property)]
    fn product_id(&self) -> u16 {
        self.get(|d| d.product_id)
    }

    #[zbus(property)]
    fn vendor_name(&self) -> String {
        self.get(|d| d.vendor_name.clone())
    }

    #[zbus(property)]
    fn product_name(&self) -> String {
        self.get(|d| d.product_name.clone())
    }

    #[zbus(property)]
    fn serial_number(&self) -> String {
        self.get(|d| d.serial.clone())
    }

    #[zbus(property)]
    fn power_input(&self) -> bool {
        self.get(|d| d.power_input)
    }

    /// The cover has a light behind its logo.
    #[zbus(property)]
    fn has_light(&self) -> bool {
        self.get(|d| light::has_light(d.vendor_id, d.product_id))
    }

    /// Breathes the logo's light at `level`; at 0 it goes out, and the
    /// cover's power with it.
    async fn light(&mut self, level: u8) -> fdo::Result<()> {
        if !self.has_light() {
            return Err(fdo::Error::NotSupported("no light in this cover".into()));
        }
        let lit = async {
            if level == 0 {
                return Ok(());
            }
            power(true)?;
            Timer::after(Duration::from_millis(50)).await;
            light::breathe(&mut I2c::new(open_bus()?), level)
        }
        .await;
        if (level == 0 || lit.is_err()) && !self.get(|d| d.leave_power_on) {
            power(false).map_err(|e| fdo::Error::Failed(e.to_string()))?;
        }
        lit.map_err(|e| fdo::Error::Failed(e.to_string()))
    }

    /// The bus, as an i2c-dev descriptor, for the attached cover's handler
    /// only.
    async fn borrow_bus(
        &self,
        #[zbus(header)] header: Header<'_>,
        #[zbus(connection)] conn: &zbus::Connection,
    ) -> fdo::Result<OwnedFd> {
        let denied = |why: &str| fdo::Error::AccessDenied(why.into());
        let unit = self
            .handler
            .as_deref()
            .ok_or_else(|| denied("no cover handler is running"))?;
        let sender = header.sender().ok_or_else(|| denied("unknown caller"))?;
        let pid = fdo::DBusProxy::new(conn)
            .await?
            .get_connection_unix_process_id(sender.clone().into())
            .await?;
        let cgroup = fs::read_to_string(format!("/proc/{pid}/cgroup")).unwrap_or_default();
        if !cgroup.lines().any(|l| l.ends_with(&format!("/{unit}"))) {
            return Err(denied("the bus is lent to the cover's handler only"));
        }
        let file = open_bus().map_err(|e| fdo::Error::Failed(e.to_string()))?;
        Ok(std::os::fd::OwnedFd::from(file).into())
    }

    /// The cover raised INT.
    #[zbus(signal)]
    async fn interrupt(emitter: &SignalEmitter<'_>) -> zbus::Result<()>;
}

async fn publish(
    iface: &InterfaceRef<Toh>,
    attached: bool,
    cover: Option<Descriptor>,
    handler: Option<String>,
) -> zbus::Result<()> {
    let mut toh = iface.get_mut().await;
    toh.attached = attached;
    toh.cover = cover;
    toh.handler = handler;
    let e = iface.signal_emitter();
    toh.attached_changed(e).await?;
    toh.present_changed(e).await?;
    toh.vendor_id_changed(e).await?;
    toh.product_id_changed(e).await?;
    toh.vendor_name_changed(e).await?;
    toh.product_name_changed(e).await?;
    toh.serial_number_changed(e).await?;
    toh.power_input_changed(e).await?;
    toh.has_light_changed(e).await
}

async fn run(conn: &zbus::Connection, c: &Connector) -> Res<()> {
    let iface = conn.object_server().interface::<_, Toh>(PATH).await?;
    let systemd = SystemdProxy::new(conn).await?;
    loop {
        c.wait(Value::Inactive).await?;
        let Some((id, cover)) = attach(c).await? else {
            c.wait(Value::Active).await?;
            continue;
        };
        let unit = cover.as_ref().and_then(handler);
        if let Some(cover) = &cover {
            log(&format!(
                "{:04x}:{:04x} {} {}, handler {}",
                cover.vendor_id,
                cover.product_id,
                cover.vendor_name,
                cover.product_name,
                unit.as_deref().unwrap_or("none")
            ));
        }
        publish(&iface, true, cover, unit.clone()).await?;
        if let Some(u) = &unit {
            if let Err(e) = systemd.start_unit(u, "replace").await {
                log(&format!("{u}: {e}"));
            }
        }
        watch(c, id, iface.signal_emitter()).await?;
        log("cover detached");
        power(false)?;
        if let Some(u) = &unit {
            if let Err(e) = systemd.stop_unit(u, "replace").await {
                log(&format!("{u}: {e}"));
            }
        }
        publish(&iface, false, None, None).await?;
    }
}

fn main() -> ExitCode {
    let served = zbus::block_on(async {
        power(false)?;
        let c = Connector::open()?;
        let conn = zbus::connection::Builder::system()
            .serve_at(PATH, Toh::default())
            .name(BUS_NAME)
            .build()
            .await?;
        run(&conn, &c).await
    });
    if let Err(e) = served {
        log(&e.to_string());
    }
    if let Err(e) = power(false) {
        log(&format!("5 V left as it was: {e}"));
    }
    ExitCode::FAILURE
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The ID input with `r` ohms to ground: 1.8 V through 8.85 kOhm
    /// (BRINGUP.md).
    fn mv(r: u32) -> u32 {
        1800 * r / (r + 8_850)
    }

    #[test]
    fn identifies_the_jp2601_resistors() {
        // 1 % resistors.
        for (r, id) in [
            (6_200, Id::NoMemory),
            (10_000, Id::Small),
            (15_000, Id::Large),
        ] {
            for r in [r * 99 / 100, r, r * 101 / 100] {
                assert_eq!(identify(mv(r)), id, "{r} ohms, {} mV", mv(r));
            }
        }
    }

    #[test]
    fn open_pads_are_no_cover() {
        // Nothing to ground: the pull-up's 1.8 V, up to the ADC's full scale.
        assert_eq!(identify(1800), Id::Absent);
        assert_eq!(identify(1840), Id::Absent);
    }

    #[test]
    fn the_measured_reading_is_a_jolla_cover() {
        // JP2601 with INT low: VIN6 955 mV open, as the stock kernel reads an
        // Inari Blue (954), 10 kOhm.
        assert_eq!(identify(955), Id::Small);
    }

    #[test]
    fn readings_between_the_bands_are_no_cover() {
        for mv in [0, 400, 599, 1_200, 1_500, 1_749] {
            assert_eq!(identify(mv), Id::Unknown, "{mv} mV");
        }
    }

    /// Nothing on the bus: every address NACKs.
    struct Nack;

    impl Bus for Nack {
        fn write(&mut self, _: u8, _: &[u8]) -> io::Result<()> {
            Err(io::Error::from_raw_os_error(libc::ENXIO))
        }
        fn read(&mut self, _: u8, _: usize) -> io::Result<Vec<u8>> {
            Err(io::Error::from_raw_os_error(libc::ENXIO))
        }
    }

    #[test]
    fn a_cover_whose_memory_nacks_has_no_descriptor() {
        assert!(read_memory(&mut Nack, Id::Small).is_err());
        assert!(read_memory(&mut Nack, Id::Large).is_err());
    }

    #[test]
    fn a_cover_without_a_descriptor_is_attached_but_not_present() {
        let toh = Toh {
            attached: true,
            ..Toh::default()
        };
        assert!(toh.attached() && !toh.present());
        assert_eq!(toh.vendor_id(), 0);
    }

    /// A 24C16: 256 bytes at each of 0x50-0x57.
    struct Eeprom {
        data: Vec<u8>,
        last: u8,
    }

    impl Bus for Eeprom {
        fn write(&mut self, address: u8, bytes: &[u8]) -> io::Result<()> {
            assert_eq!(bytes, [0]);
            self.last = address;
            Ok(())
        }
        fn read(&mut self, address: u8, len: usize) -> io::Result<Vec<u8>> {
            assert_eq!(address, self.last);
            let at = usize::from(address - MEMORY) * 256;
            Ok(self.data[at..at + len].to_vec())
        }
    }

    #[test]
    fn reads_only_the_blocks_the_descriptor_takes() {
        // A 0x110-byte payload: the descriptor ends in the second block.
        let mut data = b"JTOH\0\0\0\0\0\0\0\x01\0\0\x01\x10".to_vec();
        data.resize(2048, 0xff);
        let mut e = Eeprom { data, last: 0 };
        let read = read_memory(&mut e, Id::Small).map(|d| d.len()).ok();
        assert_eq!((read, e.last), (Some(512), 0x51));
    }

    #[test]
    fn a_blank_memory_is_not_read_past_its_first_block() {
        let mut e = Eeprom {
            data: vec![0xff; 2048],
            last: 0,
        };
        assert!(read_memory(&mut e, Id::Small).is_err());
        assert_eq!(e.last, MEMORY);
    }
}
