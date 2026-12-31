//! The status LED, while the screen is off, as phones with one have long
//! used it: a slow pulse is something waiting, in the colour of the app it
//! came from, until the phone is unlocked; a quick red flash is a low
//! battery; a steady light is the charger, amber while it charges and green
//! when it is full. Do not disturb keeps it dark, and in a dark room it is
//! dim. A back cover with a light behind its logo pulses along with what is
//! waiting, for a phone on its face. Where the LED controller breathes it (`hw_pattern`, on the pattern
//! trigger udev sets) the CPU sleeps through that; elsewhere it blinks.
//! udev/70-marathon-shell.rules lets the session write it.

use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::{LazyLock, Mutex, MutexGuard, OnceLock, PoisonError};
use std::time::Duration;

use crate::{ambience, apps, clock, cover, display, io, log};

type Rgb = [u8; 3];

/// Something unread, and the app that posted it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Waiting {
    /// Seconds.
    pub at: i64,
    /// A missed call comes before anything else.
    pub call: bool,
    pub app: String,
}

#[derive(Clone, Debug, PartialEq, Eq)]
enum Show {
    Off,
    Waiting(String),
    LowBattery,
    Charging,
    Full,
}

/// Rise, hold, fall and off, in ms: a breath every 4.2 s.
const BREATH: [u32; 4] = [1040, 40, 1040, 2100];
const FLASH: [u32; 4] = [40, 130, 130, 4200];

/// How a show looks: its colour, its level out of 255 in a lit room and in
/// a dark one, and its pulse; none is steady.
struct Look {
    rgb: Rgb,
    level: (u32, u32),
    pulse: Option<[u32; 4]>,
}

fn look(show: &Show) -> Look {
    let of = |rgb, level, pulse| Look { rgb, level, pulse };
    match show {
        Show::Off => of([0; 3], (0, 0), None),
        Show::Waiting(app) => of(colour(app), (255, 40), Some(BREATH)),
        Show::LowBattery => of([255, 0, 0], (255, 40), Some(FLASH)),
        Show::Charging => of([255, 64, 0], (60, 12), None),
        Show::Full => of([0, 255, 0], (60, 12), None),
    }
}

/// The colour of `app`'s icon; white for one without a colour.
fn colour(app: &str) -> Rgb {
    static COLOURS: LazyLock<Mutex<HashMap<String, Rgb>>> = LazyLock::new(Mutex::default);
    let mut colours = COLOURS.lock().unwrap_or_else(PoisonError::into_inner);
    if let Some(rgb) = colours.get(app) {
        return *rgb;
    }
    let Some(rgb) = apps::get(app).map(|a| ambience::icon_light(&a.icon)) else {
        return [255; 3];
    };
    colours.insert(app.to_owned(), rgb);
    rgb
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Battery {
    Fine,
    Low,
    Charging,
    Full,
}

struct State {
    screen_on: bool,
    unlocked: bool,
    /// Do not disturb is on, or the light is switched off.
    dark: bool,
    /// The apps that do not light it.
    unlit: Vec<String>,
    /// Seconds: notifications from before then were seen.
    seen: i64,
    unread: Vec<Waiting>,
    battery: Battery,
    shown: Option<Show>,
    /// Counts what was shown, so that a pulse knows it is over.
    turn: u64,
}

impl State {
    const fn new(now: i64) -> Self {
        Self {
            screen_on: true,
            unlocked: false,
            dark: false,
            unlit: Vec::new(),
            seen: now,
            unread: Vec::new(),
            battery: Battery::Fine,
            shown: None,
            turn: 0,
        }
    }

    /// What came while the phone was unlocked was seen.
    const fn touch(&mut self, now: i64) {
        if self.unlocked {
            self.seen = now;
        }
    }

    fn show(&self) -> Show {
        if self.screen_on || self.dark {
            return Show::Off;
        }
        let new = self
            .unread
            .iter()
            .filter(|w| w.at >= self.seen && !self.unlit.contains(&w.app));
        if let Some(waiting) = new.max_by_key(|w| (w.call, w.at)) {
            return Show::Waiting(waiting.app.clone());
        }
        match self.battery {
            Battery::Low => Show::LowBattery,
            Battery::Charging => Show::Charging,
            Battery::Full => Show::Full,
            Battery::Fine => Show::Off,
        }
    }
}

static STATE: LazyLock<Mutex<State>> = LazyLock::new(|| Mutex::new(State::new(clock::now())));
/// What the LED shows, once written, and whether dimmed.
static WRITTEN: Mutex<Option<(Show, bool)>> = Mutex::new(None);
static LED: OnceLock<Option<Led>> = OnceLock::new();

fn state() -> MutexGuard<'static, State> {
    STATE.lock().unwrap_or_else(PoisonError::into_inner)
}

struct Channel {
    dir: PathBuf,
    /// Red, green or blue; none for a single-colour LED.
    colour: Option<usize>,
    max: u32,
}

struct Led {
    channels: Vec<Channel>,
    breathes: bool,
}

impl Led {
    /// It has levels between off and on.
    fn dims(&self) -> bool {
        self.channels.iter().all(|c| c.max > 1)
    }
}

/// The red, green and blue status LEDs; else one status LED, green first.
fn find(root: &Path) -> Option<Led> {
    let mut names: Vec<String> = std::fs::read_dir(root)
        .ok()?
        .flatten()
        .map(|e| e.file_name().to_string_lossy().into_owned())
        .filter(|n| n.ends_with(":status"))
        .collect();
    names.sort_by_key(|n| (!n.starts_with("green:"), n.clone()));
    let rgb = ["red:", "green:", "blue:"].map(|c| names.iter().find(|n| n.starts_with(c)));
    let picked: Vec<(&String, Option<usize>)> = if rgb.iter().all(Option::is_some) {
        rgb.into_iter().flatten().zip((0..3).map(Some)).collect()
    } else {
        vec![(names.first()?, None)]
    };
    let channels = picked
        .into_iter()
        .map(|(name, colour)| {
            let dir = root.join(name);
            let max = std::fs::read_to_string(dir.join("max_brightness"))
                .ok()?
                .trim()
                .parse()
                .ok()?;
            Some(Channel { dir, colour, max })
        })
        .collect::<Option<Vec<_>>>()?;
    let breathes = channels.iter().all(|c| c.dir.join("hw_pattern").exists());
    Some(Led { channels, breathes })
}

/// The phone has one.
pub fn present() -> bool {
    led().is_some()
}

fn led() -> Option<&'static Led> {
    LED.get_or_init(|| find(Path::new("/sys/class/leds")))
        .as_ref()
}

/// A channel's brightness: `c` of a colour at `level`, both out of 255. One
/// that is only on or off is on for a colour's stronger parts, amber's green
/// among them.
fn brightness(c: u8, level: u32, max: u32) -> u32 {
    let strong = c >= 48;
    if max == 1 {
        return u32::from(strong && level > 0);
    }
    let dimmed = u32::from(c) * level * max / (255 * 255);
    dimmed.max(u32::from(strong && level > 0))
}

/// Off, and before a steady light, is an empty pattern: brightness 0 would
/// drop the trigger, and with it `hw_pattern`'s access.
fn write(led: &Led, look: &Look, dim: bool) -> std::io::Result<()> {
    let level = if dim { look.level.1 } else { look.level.0 };
    for channel in &led.channels {
        let c = channel
            .colour
            .map_or_else(|| look.rgb.into_iter().max().unwrap_or(0), |c| look.rgb[c]);
        let on = brightness(c, level, channel.max);
        if led.breathes {
            let pattern = match look.pulse {
                Some([rise, hold, fall, off]) if on > 0 => {
                    format!("0 {rise} {on} {hold} {on} {fall} 0 {off}\n")
                }
                _ => "\n".to_owned(),
            };
            std::fs::write(channel.dir.join("hw_pattern"), pattern)?;
        }
        if !led.breathes || (look.pulse.is_none() && on > 0) {
            std::fs::write(channel.dir.join("brightness"), format!("{on}\n"))?;
        }
    }
    Ok(())
}

/// Below this many lux a full light is a nuisance.
const DARK: f64 = 3.0;
/// Whether the room is dark: by the light sensor, and with that covered, by
/// the hour.
fn dark() -> bool {
    display::lux().map_or_else(
        || clock::local(clock::now()).is_some_and(|t| !(7..22).contains(&t.tm_hour)),
        |lux| lux < DARK,
    )
}

/// How often a light that stays on looks at the room again.
const LOOK_AGAIN: Duration = Duration::from_secs(300);
/// A pulse where the controller has none.
const BLINK: [Duration; 2] = [Duration::from_millis(250), Duration::from_millis(3950)];

/// Writes turn `turn`'s light, or its `lit` half, and says when to come
/// back; `None` once it is over or needs nothing more.
fn draw(led: &Led, turn: u64, lit: bool) -> std::io::Result<Option<Duration>> {
    let mut written = WRITTEN.lock().unwrap_or_else(PoisonError::into_inner);
    let show = {
        let s = state();
        if s.turn != turn {
            return Ok(None);
        }
        s.shown.clone().unwrap_or(Show::Off)
    };
    let mut look = look(&show);
    let dark = show != Show::Off && (led.dims() || cover::has_light()) && dark();
    let level = if dark { look.level.1 } else { look.level.0 };
    cover::light(match show {
        Show::Waiting(_) => u8::try_from(level).unwrap_or(u8::MAX),
        _ => 0,
    });
    if look.pulse.is_some() && !led.breathes {
        if !lit {
            look.level = (0, 0);
        }
        write(led, &look, false)?;
        *written = None;
        return Ok(Some(BLINK[usize::from(!lit)]));
    }
    let dims = show != Show::Off && led.dims();
    let dim = dims && dark;
    let want = Some((show, dim));
    if *written != want {
        write(led, &look, dim)?;
        *written = want;
    }
    Ok(dims.then_some(LOOK_AGAIN))
}

fn apply(mut s: MutexGuard<'static, State>) {
    let show = s.show();
    if s.shown.as_ref() == Some(&show) {
        return;
    }
    s.shown = Some(show);
    s.turn += 1;
    let turn = s.turn;
    drop(s);
    let Some(led) = led() else {
        return;
    };
    // The latest wins, whichever write runs first.
    io::spawn(async move {
        let mut lit = true;
        loop {
            match blocking::unblock(move || draw(led, turn, lit)).await {
                Ok(Some(rest)) => async_io::Timer::after(rest).await,
                Ok(None) => return,
                Err(e) => return log::warn("status_led", e),
            };
            lit = !lit;
        }
    });
}

/// The unread notifications that light it.
pub fn notifications(unread: impl IntoIterator<Item = Waiting>) {
    let mut s = state();
    s.unread = unread.into_iter().collect();
    apply(s);
}

/// The light's switch and Do not disturb, and the apps switched off.
pub fn allow(on: bool, unlit: Vec<String>) {
    let mut s = state();
    s.dark = !on;
    s.unlit = unlit;
    apply(s);
}

/// The screen went on or off.
pub fn screen(on: bool) {
    let mut s = state();
    s.touch(clock::now());
    s.screen_on = on;
    apply(s);
}

/// The phone locked or unlocked.
pub fn locked(locked: bool) {
    let mut s = state();
    s.touch(clock::now());
    s.unlocked = !locked;
    s.touch(clock::now());
    apply(s);
}

pub fn battery(battery: Battery) {
    let mut s = state();
    s.battery = battery;
    apply(s);
}

#[cfg(test)]
#[allow(clippy::unwrap_used, reason = "tests")]
mod tests {
    use super::{brightness, find, look, write, Battery, Look, Show, State, Waiting, BREATH};

    fn leds(names: &[&str], max: u32, hw: bool) -> tempfile::TempDir {
        let root = tempfile::tempdir().unwrap();
        for name in names {
            let dir = root.path().join(name);
            std::fs::create_dir(&dir).unwrap();
            std::fs::write(dir.join("brightness"), "0").unwrap();
            std::fs::write(dir.join("max_brightness"), format!("{max}\n")).unwrap();
            if hw {
                std::fs::write(dir.join("hw_pattern"), "").unwrap();
            }
        }
        root
    }

    const RGB: [&str; 3] = ["blue:status", "green:status", "red:status"];

    fn read(root: &tempfile::TempDir, name: &str, file: &str) -> String {
        std::fs::read_to_string(root.path().join(name).join(file)).unwrap()
    }

    fn blue() -> Look {
        Look {
            rgb: [0, 0, 255],
            level: (255, 40),
            pulse: Some(BREATH),
        }
    }

    #[test]
    fn something_waiting_breathes_and_the_charger_is_steady() {
        let root = leds(&[RGB[0], RGB[1], RGB[2], "white:flash"], 255, true);
        let led = find(root.path()).unwrap();
        assert!(led.breathes && led.dims());
        write(&led, &blue(), false).unwrap();
        assert_eq!(
            read(&root, "blue:status", "hw_pattern"),
            "0 1040 255 40 255 1040 0 2100\n"
        );
        assert_eq!(read(&root, "red:status", "hw_pattern"), "\n");
        write(&led, &blue(), true).unwrap();
        assert_eq!(
            read(&root, "blue:status", "hw_pattern"),
            "0 1040 40 40 40 1040 0 2100\n"
        );
        write(&led, &look(&Show::Charging), false).unwrap();
        for (name, level) in [("red:status", "60\n"), ("green:status", "15\n")] {
            assert_eq!(read(&root, name, "hw_pattern"), "\n");
            assert_eq!(read(&root, name, "brightness"), level);
        }
        assert_eq!(read(&root, "blue:status", "hw_pattern"), "\n");
        // Never brightness 0, which drops the trigger.
        assert_eq!(read(&root, "blue:status", "brightness"), "0");
        write(&led, &look(&Show::Off), false).unwrap();
        assert_eq!(read(&root, "red:status", "hw_pattern"), "\n");
        assert_eq!(read(&root, "red:status", "brightness"), "60\n");
    }

    #[test]
    fn an_led_that_is_only_on_or_off_mixes_what_it_can() {
        let root = leds(&RGB, 1, false);
        let led = find(root.path()).unwrap();
        assert!(!led.breathes && !led.dims());
        write(&led, &look(&Show::Charging), false).unwrap();
        let lit = |name| read(&root, name, "brightness") == "1\n";
        assert!(lit("red:status") && lit("green:status") && !lit("blue:status"));
        write(&led, &look(&Show::LowBattery), false).unwrap();
        assert!(lit("red:status") && !lit("green:status"));
        write(&led, &look(&Show::Off), false).unwrap();
        assert!(!lit("red:status"));
        assert_eq!(brightness(64, 12, 255), 3);
        assert_eq!(brightness(64, 3, 255), 1, "a dim amber keeps its green");
    }

    #[test]
    fn one_status_led_shows_every_colour() {
        let root = leds(&["green:status", "white:flash"], 255, false);
        let led = find(root.path()).unwrap();
        write(&led, &blue(), false).unwrap();
        assert_eq!(read(&root, "green:status", "brightness"), "255\n");
        assert!(find(leds(&["white:flash"], 255, false).path()).is_none());
    }

    fn waiting(at: i64, app: &str) -> Waiting {
        Waiting {
            at,
            call: app == "phone",
            app: app.into(),
        }
    }

    fn shows(app: &str) -> Show {
        Show::Waiting(app.into())
    }

    #[test]
    fn it_lights_with_the_screen_off_for_what_came_since_the_phone_was_unlocked() {
        let mut s = State::new(100);
        s.screen_on = false;
        s.unread = vec![waiting(50, "phone")];
        assert_eq!(s.show(), Show::Off, "from before the shell started");
        s.unread.push(waiting(120, "messages"));
        assert_eq!(s.show(), shows("messages"));
        s.unread.push(waiting(130, "phone"));
        s.unread.push(waiting(140, "mail"));
        assert_eq!(s.show(), shows("phone"), "a missed call first");

        // Woken on the lock screen and off again: still to see.
        s.touch(150);
        s.screen_on = true;
        assert_eq!(s.show(), Show::Off);
        s.touch(160);
        s.screen_on = false;
        assert_eq!(s.show(), shows("phone"));

        s.unlocked = true;
        s.touch(170);
        assert_eq!(s.show(), Show::Off);
    }

    #[test]
    fn the_newest_app_lights_it_but_not_one_switched_off() {
        let mut s = State::new(0);
        s.screen_on = false;
        s.unread = vec![waiting(1, "mail"), waiting(2, "messages")];
        assert_eq!(s.show(), shows("messages"));
        s.unlit = vec!["messages".into()];
        assert_eq!(s.show(), shows("mail"));
        s.battery = Battery::Charging;
        s.dark = true;
        assert_eq!(s.show(), Show::Off, "do not disturb");
    }

    #[test]
    fn notifications_come_before_the_battery() {
        let mut s = State::new(0);
        s.screen_on = false;
        for (battery, show) in [
            (Battery::Charging, Show::Charging),
            (Battery::Full, Show::Full),
            (Battery::Low, Show::LowBattery),
            (Battery::Fine, Show::Off),
        ] {
            s.battery = battery;
            assert_eq!(s.show(), show);
        }
        s.battery = Battery::Full;
        s.unread = vec![waiting(1, "mail")];
        assert_eq!(s.show(), shows("mail"));
    }
}
