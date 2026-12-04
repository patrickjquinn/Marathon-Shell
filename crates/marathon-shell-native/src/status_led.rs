//! The status LED: while the screen is off, what came since the phone was
//! last unlocked, a missed call blue and anything else green; failing that a
//! low battery red, or charging amber. Otherwise it is off. Where the LED
//! controller breathes it (`hw_pattern`, on the pattern trigger udev sets)
//! the CPU sleeps through that; elsewhere it is steady.
//! udev/70-marathon-shell.rules lets the session write it.

use std::path::{Path, PathBuf};
use std::sync::{LazyLock, Mutex, MutexGuard, OnceLock, PoisonError};

use crate::{clock, io, log};

/// What an unread notification lights.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum Kind {
    Notification,
    Call,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Show {
    Off,
    Call,
    Notification,
    LowBattery,
    Charging,
}

/// Rise, hold, fall and off, in ms: a breath every 4.2 s.
const BREATH: [u32; 4] = [1040, 40, 1040, 2100];
const BLINK: [u32; 4] = [130, 260, 260, 4200];
const SLOW: [u32; 4] = [1600, 510, 1600, 510];

/// Red, green and blue out of 255, and the breath.
const fn look(show: Show) -> ([u32; 3], [u32; 4]) {
    match show {
        Show::Off => ([0, 0, 0], BREATH),
        Show::Call => ([0, 0, 255], BREATH),
        Show::Notification => ([0, 255, 0], BREATH),
        Show::LowBattery => ([255, 0, 0], BLINK),
        Show::Charging => ([255, 64, 0], SLOW),
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Battery {
    Fine,
    Low,
    Charging,
}

struct State {
    screen_on: bool,
    unlocked: bool,
    /// Seconds: notifications from before then were seen.
    seen: i64,
    /// When each unread notification that lights it came, and its kind.
    unread: Vec<(i64, Kind)>,
    battery: Battery,
    shown: Option<Show>,
}

impl State {
    const fn new(now: i64) -> Self {
        Self {
            screen_on: true,
            unlocked: false,
            seen: now,
            unread: Vec::new(),
            battery: Battery::Fine,
            shown: None,
        }
    }

    /// What came while the phone was unlocked was seen.
    const fn touch(&mut self, now: i64) {
        if self.unlocked {
            self.seen = now;
        }
    }

    fn show(&self) -> Show {
        if self.screen_on {
            return Show::Off;
        }
        let new = self.unread.iter().filter(|(at, _)| *at >= self.seen);
        match new.map(|(_, kind)| *kind).max() {
            Some(Kind::Call) => Show::Call,
            Some(Kind::Notification) => Show::Notification,
            None => match self.battery {
                Battery::Low => Show::LowBattery,
                Battery::Charging => Show::Charging,
                Battery::Fine => Show::Off,
            },
        }
    }
}

static STATE: LazyLock<Mutex<State>> = LazyLock::new(|| Mutex::new(State::new(clock::now())));
/// What the LED shows, once written.
static WRITTEN: Mutex<Option<Show>> = Mutex::new(None);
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

fn led() -> Option<&'static Led> {
    LED.get_or_init(|| find(Path::new("/sys/class/leds")))
        .as_ref()
}

/// Off is an empty pattern: brightness 0 would drop the trigger, and with it
/// `hw_pattern`'s access.
fn write(led: &Led, show: Show) -> std::io::Result<()> {
    let (rgb, [rise, hold, fall, off]) = look(show);
    for channel in &led.channels {
        let level = channel
            .colour
            .map_or_else(|| rgb.into_iter().max().unwrap_or(0), |c| rgb[c])
            * channel.max
            / 255;
        if led.breathes {
            let pattern = if level == 0 {
                "\n".to_owned()
            } else {
                format!("0 {rise} {level} {hold} {level} {fall} 0 {off}\n")
            };
            std::fs::write(channel.dir.join("hw_pattern"), pattern)?;
        } else {
            std::fs::write(channel.dir.join("brightness"), format!("{level}\n"))?;
        }
    }
    Ok(())
}

fn apply(mut s: MutexGuard<'static, State>) {
    let show = s.show();
    if s.shown == Some(show) {
        return;
    }
    s.shown = Some(show);
    drop(s);
    let Some(led) = led() else {
        return;
    };
    // The latest wins, whichever write runs first.
    io::spawn(async move {
        let r = blocking::unblock(move || {
            let mut written = WRITTEN.lock().unwrap_or_else(PoisonError::into_inner);
            let want = state().shown;
            if *written != want {
                if let Some(show) = want {
                    write(led, show)?;
                }
                *written = want;
            }
            Ok::<_, std::io::Error>(())
        })
        .await;
        if let Err(e) = r {
            log::warn("status_led", e);
        }
    });
}

/// The unread notifications that light it.
pub fn notifications(unread: impl IntoIterator<Item = (i64, Kind)>) {
    let mut s = state();
    s.unread = unread.into_iter().collect();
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

pub fn battery(charging: bool, low: bool) {
    let mut s = state();
    s.battery = match (charging, low) {
        (true, _) => Battery::Charging,
        (false, true) => Battery::Low,
        (false, false) => Battery::Fine,
    };
    apply(s);
}

#[cfg(test)]
#[allow(clippy::unwrap_used, reason = "tests")]
mod tests {
    use super::{find, write, Battery, Kind, Show, State};

    fn leds(names: &[&str], hw: bool) -> tempfile::TempDir {
        let root = tempfile::tempdir().unwrap();
        for name in names {
            let dir = root.path().join(name);
            std::fs::create_dir(&dir).unwrap();
            std::fs::write(dir.join("brightness"), "0").unwrap();
            std::fs::write(dir.join("max_brightness"), "255\n").unwrap();
            if hw {
                std::fs::write(dir.join("hw_pattern"), "").unwrap();
            }
        }
        root
    }

    fn read(root: &tempfile::TempDir, name: &str, file: &str) -> String {
        std::fs::read_to_string(root.path().join(name).join(file)).unwrap()
    }

    #[test]
    fn the_rgb_status_leds_breathe_a_missed_call_blue_and_charging_amber() {
        let root = leds(
            &["blue:status", "green:status", "red:status", "white:flash"],
            true,
        );
        let led = find(root.path()).unwrap();
        assert!(led.breathes);
        write(&led, Show::Call).unwrap();
        assert_eq!(
            read(&root, "blue:status", "hw_pattern"),
            "0 1040 255 40 255 1040 0 2100\n"
        );
        assert_eq!(read(&root, "red:status", "hw_pattern"), "\n");
        assert_eq!(read(&root, "green:status", "hw_pattern"), "\n");
        write(&led, Show::Charging).unwrap();
        assert_eq!(
            read(&root, "red:status", "hw_pattern"),
            "0 1600 255 510 255 1600 0 510\n"
        );
        assert_eq!(
            read(&root, "green:status", "hw_pattern"),
            "0 1600 64 510 64 1600 0 510\n"
        );
        assert_eq!(read(&root, "blue:status", "hw_pattern"), "\n");
    }

    #[test]
    fn without_a_hardware_pattern_it_is_steady() {
        let root = leds(&["blue:status", "green:status", "red:status"], false);
        let led = find(root.path()).unwrap();
        assert!(!led.breathes);
        write(&led, Show::Notification).unwrap();
        assert_eq!(read(&root, "green:status", "brightness"), "255\n");
        assert_eq!(read(&root, "red:status", "brightness"), "0\n");
        write(&led, Show::Off).unwrap();
        assert_eq!(read(&root, "green:status", "brightness"), "0\n");
    }

    #[test]
    fn one_status_led_shows_every_colour() {
        let root = leds(&["green:status", "white:flash"], false);
        let led = find(root.path()).unwrap();
        write(&led, Show::Call).unwrap();
        assert_eq!(read(&root, "green:status", "brightness"), "255\n");
        assert!(find(leds(&["white:flash"], false).path()).is_none());
    }

    #[test]
    fn it_lights_with_the_screen_off_for_what_came_since_the_phone_was_unlocked() {
        let mut s = State::new(100);
        s.screen_on = false;
        s.unread = vec![(50, Kind::Call)];
        assert_eq!(s.show(), Show::Off, "from before the shell started");
        s.unread.push((120, Kind::Notification));
        assert_eq!(s.show(), Show::Notification);
        s.unread.push((130, Kind::Call));
        assert_eq!(s.show(), Show::Call);

        // Woken on the lock screen and off again: still to see.
        s.touch(140);
        s.screen_on = true;
        assert_eq!(s.show(), Show::Off);
        s.touch(150);
        s.screen_on = false;
        assert_eq!(s.show(), Show::Call);

        s.unlocked = true;
        s.touch(160);
        assert_eq!(s.show(), Show::Off);
    }

    #[test]
    fn notifications_come_before_the_battery() {
        let mut s = State::new(0);
        s.screen_on = false;
        s.battery = Battery::Charging;
        assert_eq!(s.show(), Show::Charging);
        s.battery = Battery::Low;
        assert_eq!(s.show(), Show::LowBattery);
        s.unread = vec![(1, Kind::Notification)];
        assert_eq!(s.show(), Show::Notification);
    }
}
