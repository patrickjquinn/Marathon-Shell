//! `Haptics`: the vibration motor. An evdev force-feedback rumble (the
//! Librem 5's pwm-vibrator, most mainline phones) has one effect uploaded at
//! start, retimed and played per buzz; older boards have a sysfs node. Both
//! are driven on the I/O thread.

use std::collections::VecDeque;
use std::path::PathBuf;
use std::pin::Pin;
use std::time::Duration;

use async_channel::{Receiver, Sender};
use cxx_qt::{CxxQtType, Threading};
use cxx_qt_lib::{QList, QVariant};
use evdev::{BusType, FFEffect, FFEffectCode, FFEffectData, FFEffectKind, FFReplay};
use zbus::fdo;
use zbus::OwnedVariant as OwnedValue;

use crate::{io, ipc, log, settings, variant};

#[cxx_qt::bridge]
pub mod qobject {
    unsafe extern "C++" {
        include!("cxx-qt-lib/qlist.h");
        type QList_QVariant = cxx_qt_lib::QList<cxx_qt_lib::QVariant>;
    }

    extern "RustQt" {
        #[qobject]
        #[qproperty(bool, available, READ, NOTIFY)]
        #[qproperty(bool, enabled, READ, WRITE, NOTIFY)]
        type Haptics = super::HapticsRust;

        #[qinvokable]
        fn vibrate(self: &Haptics, duration: i32);
        /// Milliseconds on, off, on, …
        #[qinvokable]
        #[cxx_name = "vibratePattern"]
        fn vibrate_pattern(self: &Haptics, pattern: &QList_QVariant);
        #[qinvokable]
        #[cxx_name = "cancelVibration"]
        fn cancel_vibration(self: &Haptics);
        #[qinvokable]
        fn light(self: &Haptics);
        #[qinvokable]
        fn medium(self: &Haptics);
        #[qinvokable]
        fn heavy(self: &Haptics);
        /// A gesture crossing its commit point, either way: ngfd's drag_start.
        #[qinvokable]
        fn tick(self: &Haptics);
    }

    impl cxx_qt::Threading for Haptics {}
    impl cxx_qt::Initialize for Haptics {}
}

use qobject::Haptics;

pub struct HapticsRust {
    available: bool,
    enabled: bool,
    motor: Option<Sender<Vec<Step>>>,
    /// Percent of each magnitude played.
    strength: u16,
    /// The longest a touch's feedback plays, 0 for no limit.
    max_ms: u16,
}

impl Default for HapticsRust {
    fn default() -> Self {
        Self {
            available: false,
            enabled: true,
            motor: None,
            strength: 100,
            max_ms: 0,
        }
    }
}

const FULL: u16 = 0xFFFF;

/// Plays for `ms` at `magnitude`, or stops with none, then waits `wait` ms.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct Step {
    magnitude: Option<u16>,
    ms: u16,
    wait: u16,
}

impl cxx_qt::Initialize for Haptics {
    fn initialize(mut self: Pin<&mut Self>) {
        let device = &*crate::device::VALUES;
        let strength = device.haptics_strength();
        {
            let mut rust = self.as_mut().rust_mut();
            rust.strength = strength;
            rust.max_ms = device.haptics_max_ms();
        }
        HAPTICS.set(self.qt_thread()).ok();
        ipc::export(
            "Haptic",
            Haptic1 {
                qt: self.qt_thread(),
            },
        );
        if strength == 0 {
            return;
        }
        let (tx, rx) = async_channel::bounded(16);
        let qt = self.qt_thread();
        io::spawn(async move {
            let Some(motor) = blocking::unblock(Motor::find).await else {
                return log::warn("haptics", "no vibrator");
            };
            qt.queue(|mut obj| set!(obj, available, available_changed, true))
                .ok();
            // The motor's ioctls block: on the I/O thread, a burst of pulses
            // stalled every D-Bus call the shell serves.
            let spawned = std::thread::Builder::new()
                .name("marathon-haptics".into())
                .spawn(move || async_io::block_on(run(motor, rx)));
            if let Err(e) = spawned {
                log::warn(
                    "haptics",
                    format_args!("cannot start the motor thread: {e}"),
                );
            }
        });
        self.as_mut().rust_mut().motor = Some(tx);
    }
}

static HAPTICS: std::sync::OnceLock<cxx_qt::CxxQtThread<Haptics>> = std::sync::OnceLock::new();

/// A pattern from another of the shell's Rust objects: on, off, on, … in ms.
pub(crate) fn vibrate(pattern: &[OwnedValue]) {
    let steps = pattern_steps(
        pattern
            .iter()
            .filter_map(|v| variant::number(v))
            .filter_map(|n| i32::try_from(n).ok()),
    );
    with(move |obj| obj.play(steps));
}

fn with(f: impl FnOnce(Pin<&mut Haptics>) + Send + 'static) {
    if let Some(qt) = HAPTICS.get() {
        qt.queue(f).ok();
    }
}

impl Haptics {
    fn play(&self, steps: Vec<Step>) {
        if let (true, Some(motor)) = (self.enabled, &self.motor) {
            motor.try_send(scaled(steps, self.strength)).ok();
        }
    }

    fn feedback(&self, ms: i32, magnitude: u16) {
        let ms = match self.max_ms {
            0 => ms,
            max => ms.min(max.into()),
        };
        self.play(rumble(ms, magnitude));
    }

    fn vibrate(&self, duration: i32) {
        self.play(rumble(duration, FULL));
    }

    fn vibrate_pattern(&self, pattern: &QList<QVariant>) {
        self.play(pattern_steps(
            pattern.iter().filter_map(QVariant::value::<i32>),
        ));
    }

    fn cancel_vibration(&self) {
        if let Some(motor) = &self.motor {
            motor.try_send(Vec::new()).ok();
        }
    }

    fn light(&self) {
        self.feedback(10, FULL);
    }

    fn medium(&self) {
        self.feedback(25, FULL);
    }

    fn heavy(&self) {
        self.feedback(50, FULL);
    }

    fn tick(&self) {
        self.feedback(20, 25_000);
    }
}

#[derive(Clone)]
struct Haptic1 {
    qt: cxx_qt::CxxQtThread<Haptics>,
}

#[zbus::interface(name = "org.marathonos.Shell.Haptic1")]
impl Haptic1 {
    async fn is_available(&self) -> fdo::Result<bool> {
        ipc::on_gui(&self.qt, |obj| obj.available).await
    }

    async fn light(&self) -> fdo::Result<()> {
        ipc::on_gui(&self.qt, |obj| obj.light()).await
    }

    async fn medium(&self) -> fdo::Result<()> {
        ipc::on_gui(&self.qt, |obj| obj.medium()).await
    }

    async fn heavy(&self) -> fdo::Result<()> {
        ipc::on_gui(&self.qt, |obj| obj.heavy()).await
    }

    async fn vibrate(&self, duration: i32) -> fdo::Result<()> {
        ipc::on_gui(&self.qt, move |obj| obj.vibrate(duration)).await
    }

    #[allow(
        clippy::unused_self,
        clippy::needless_pass_by_value,
        reason = "a D-Bus method's arguments"
    )]
    fn vibrate_pattern(&self, pattern: Vec<OwnedValue>) {
        vibrate(&pattern);
    }

    /// Android's vibrations: (ms, strength 0 to 255) one after another, in
    /// place of what is playing, when vibration is on; none stop it.
    #[allow(clippy::unused_self, reason = "a D-Bus method")]
    fn play(&self, steps: Vec<(u16, u8)>) {
        settings::with(move |s| {
            if *s.vibration_enabled() {
                with(move |obj| obj.play(strength_steps(&steps)));
            }
        });
    }

    async fn stop(&self) -> fdo::Result<()> {
        ipc::on_gui(&self.qt, |obj| obj.cancel_vibration()).await
    }
}

fn ms(value: i32) -> u16 {
    u16::try_from(value.max(1)).unwrap_or(u16::MAX)
}

/// One buzz, with a stop after it for motors that don't time themselves.
fn rumble(duration: i32, magnitude: u16) -> Vec<Step> {
    vec![Step {
        magnitude: Some(magnitude),
        ms: ms(duration),
        wait: ms(duration).saturating_add(100),
    }]
}

/// At `strength` percent; a buzz never rounds down to a stop.
fn scaled(mut steps: Vec<Step>, strength: u16) -> Vec<Step> {
    for step in &mut steps {
        step.magnitude = step.magnitude.map(|m| {
            u16::try_from((u32::from(m) * u32::from(strength) / 100).max(1)).unwrap_or(FULL)
        });
    }
    steps
}

fn pattern_steps(pattern: impl Iterator<Item = i32>) -> Vec<Step> {
    let mut steps: Vec<Step> = pattern
        .enumerate()
        .map(|(i, d)| {
            let on = i % 2 == 0;
            Step {
                magnitude: on.then_some(FULL),
                ms: if on { ms(d) } else { 0 },
                wait: ms(d),
            }
        })
        .collect();
    if !steps.is_empty() {
        steps.push(Step {
            magnitude: None,
            ms: 0,
            wait: 50,
        });
    }
    steps
}

/// As `pattern_steps`, each at its own strength; none stop the motor.
fn strength_steps(steps: &[(u16, u8)]) -> Vec<Step> {
    let mut steps: Vec<Step> = steps
        .iter()
        .map(|&(ms, strength)| Step {
            magnitude: (strength > 0).then(|| u16::from(strength) * 257),
            ms: if strength > 0 { ms } else { 0 },
            wait: ms,
        })
        .collect();
    if let Some(last) = steps.last_mut() {
        last.wait = last.wait.saturating_add(100);
    }
    steps
}

enum Motor {
    Rumble(FFEffect),
    /// Writes the duration to start, 0 to stop.
    Sysfs(PathBuf),
}

impl Motor {
    fn find() -> Option<Self> {
        let rumble = evdev::enumerate().find_map(|(_, mut device)| {
            if !on_board(device.input_id().bus_type())
                || !device
                    .supported_ff()
                    .is_some_and(|ff| ff.contains(FFEffectCode::FF_RUMBLE))
            {
                return None;
            }
            device.upload_ff_effect(effect(25, FULL)).ok()
        });
        if let Some(effect) = rumble {
            return Some(Self::Rumble(effect));
        }
        [
            "/sys/class/leds/vibrator/brightness",
            "/sys/class/leds/vibrator/activate",
            "/sys/class/timed_output/vibrator/enable",
            "/sys/devices/virtual/timed_output/vibrator/enable",
        ]
        .into_iter()
        .map(PathBuf::from)
        .find(|p| p.exists())
        .map(Self::Sysfs)
    }

    fn play(&mut self, ms: u16, magnitude: u16) {
        let played = match self {
            Self::Rumble(e) => e.update(effect(ms, magnitude)).and_then(|()| e.play(1)),
            Self::Sysfs(path) => std::fs::write(path, ms.to_string()),
        };
        if let Err(e) = played {
            log::warn("haptics", e);
        }
    }

    fn stop(&mut self) {
        let stopped = match self {
            Self::Rumble(e) => e.stop(),
            Self::Sysfs(path) => std::fs::write(path, "0"),
        };
        if let Err(e) = stopped {
            log::warn("haptics", e);
        }
    }
}

/// Game controllers and uinput devices rumble too; only the phone's own motor
/// is a vibrator.
fn on_board(bus: BusType) -> bool {
    ![
        BusType::BUS_USB,
        BusType::BUS_BLUETOOTH,
        BusType::BUS_VIRTUAL,
    ]
    .contains(&bus)
}

fn effect(ms: u16, magnitude: u16) -> FFEffectData {
    FFEffectData {
        direction: 0,
        trigger: evdev::FFTrigger::default(),
        replay: FFReplay {
            length: ms,
            delay: 0,
        },
        kind: FFEffectKind::Rumble {
            strong_magnitude: magnitude,
            weak_magnitude: magnitude,
        },
    }
}

/// Plays each request's steps until a newer one replaces them, then stops.
async fn run(mut motor: Motor, requests: Receiver<Vec<Step>>) {
    let mut steps: VecDeque<Step> = VecDeque::new();
    let mut wait = None;
    loop {
        match io::recv_within(&requests, wait).await {
            Some(Err(_)) => return,
            Some(Ok(mut new)) => {
                // A burst plays only its newest request.
                while let Ok(newer) = requests.try_recv() {
                    new = newer;
                }
                if new.is_empty() {
                    motor.stop();
                }
                steps = new.into();
            }
            None => {}
        }
        match steps.pop_front() {
            Some(step) => {
                match step.magnitude {
                    Some(m) => motor.play(step.ms, m),
                    None => motor.stop(),
                }
                wait = Some(Duration::from_millis(step.wait.into()));
            }
            None => {
                if wait.take().is_some() {
                    motor.stop();
                }
            }
        }
    }
}

#[cfg(test)]
#[allow(clippy::unwrap_used, reason = "tests")]
mod tests {
    use super::{on_board, pattern_steps, rumble, run, scaled, strength_steps, Motor, Step, FULL};
    use evdev::BusType;
    use std::time::{Duration, Instant};

    #[test]
    fn a_pattern_alternates_on_and_off_then_rests() {
        let on = |ms| Step {
            magnitude: Some(FULL),
            ms,
            wait: ms,
        };
        let off = |wait| Step {
            magnitude: None,
            ms: 0,
            wait,
        };
        assert_eq!(
            pattern_steps([500, 500, 200].into_iter()),
            [on(500), off(500), on(200), off(50)]
        );
        assert_eq!(pattern_steps(std::iter::empty()), []);
        assert_eq!(
            rumble(25, 100),
            [Step {
                magnitude: Some(100),
                ms: 25,
                wait: 125
            }]
        );
    }

    #[test]
    fn steps_play_at_their_own_strength() {
        let step = |magnitude, ms, wait| Step {
            magnitude,
            ms,
            wait,
        };
        assert_eq!(
            strength_steps(&[(20, 255), (100, 0), (20, 1)]),
            [
                step(Some(FULL), 20, 20),
                step(None, 0, 100),
                step(Some(257), 20, 120)
            ]
        );
        assert_eq!(strength_steps(&[(u16::MAX, 2)])[0].wait, u16::MAX);
        assert_eq!(strength_steps(&[]), []);
    }

    #[test]
    fn only_the_phones_own_motor_is_a_vibrator() {
        assert!(on_board(BusType(0)));
        assert!(on_board(BusType::BUS_I2C));
        assert!(!on_board(BusType::BUS_USB));
        assert!(!on_board(BusType::BUS_BLUETOOTH));
        assert!(!on_board(BusType::BUS_VIRTUAL));
    }

    #[test]
    fn strength_scales_each_buzz() {
        let steps = [rumble(10, FULL), pattern_steps([500, 500].into_iter())].concat();
        let magnitudes = |steps: Vec<Step>| steps.iter().map(|s| s.magnitude).collect::<Vec<_>>();
        assert_eq!(
            magnitudes(scaled(steps.clone(), 100)),
            [Some(FULL), Some(FULL), None, None]
        );
        assert_eq!(
            magnitudes(scaled(steps, 20)),
            [Some(13_107), Some(13_107), None, None]
        );
        assert_eq!(magnitudes(scaled(rumble(10, 3), 20)), [Some(1)]);
    }

    /// The GUI thread only queues a buzz: a motor stuck in its write (a FIFO
    /// nobody reads) must not hold up a burst of key presses.
    #[test]
    fn a_stuck_motor_never_holds_up_a_tap() {
        let dir = tempfile::tempdir().unwrap();
        let fifo = dir.path().join("vibrator");
        assert!(std::process::Command::new("mkfifo")
            .arg(&fifo)
            .status()
            .unwrap()
            .success());
        let (tx, rx) = async_channel::bounded(16);
        std::thread::spawn(move || async_io::block_on(run(Motor::Sysfs(fifo), rx)));
        let started = Instant::now();
        for _ in 0..1000 {
            tx.try_send(scaled(rumble(10, FULL), 20)).ok();
        }
        let took = started.elapsed();
        assert!(took < Duration::from_millis(50), "{took:?}");
    }
}
