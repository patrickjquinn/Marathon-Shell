//! The e-paper waveform policy. A bistable panel holds its picture at no
//! cost, so the ladder is waveforms, not refresh rates: `fast` the moment a
//! finger drags or content moves, `text` while typing, the resting waveform
//! once the screen is still, and a flashing clear when asked for, once the
//! screen rests after most of it changed, or when it has stayed still after
//! enough drawing in `fast`.
//! `clean` is never chosen: entering it flashes.
//!
//! Pure: the shell feeds it input and frames with their times, applies the
//! actions `poll` returns and calls `poll` again by `deadline`.
//! `docs/design/EINK_MODE.md` has the reasoning.

use std::collections::VecDeque;
use std::time::{Duration, Instant};

/// The panel's waveforms, named by behaviour (the interim sysfs ABI's names).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Waveform {
    /// Full grey, slowest, cleanest.
    Quality,
    /// Grey with less ghosting; entering it flashes twice.
    Clean,
    /// Nearly two-level: crisp text.
    Text,
    /// Two-level, fastest, ghosts.
    Fast,
}

impl Waveform {
    pub const fn name(self) -> &'static str {
        match self {
            Self::Quality => "quality",
            Self::Clean => "clean",
            Self::Text => "text",
            Self::Fast => "fast",
        }
    }

    pub fn parse(name: &str) -> Option<Self> {
        match name.trim() {
            "quality" => Some(Self::Quality),
            "clean" => Some(Self::Clean),
            "text" => Some(Self::Text),
            "fast" => Some(Self::Fast),
            _ => None,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Input {
    /// A finger or button went down, in device pixels.
    Press {
        x: f32,
        y: f32,
    },
    Move {
        x: f32,
        y: f32,
    },
    Release,
    /// A wheel or trackpad scroll.
    Scroll,
    /// A key was typed, on the hardware keyboard or the on-screen one.
    Key,
    /// Clients redrew this share of the screen (0 to 1) for the next frame.
    Damage {
        share: f32,
    },
    /// The compositor presented a frame.
    Frame,
    /// The user asked for a clear: the refresh key, tile or button.
    Clear,
    /// Most of the screen changed at once: an app switch, Home.
    Replaced,
    /// The lock screen went away: cleared once it rests, however soon after
    /// the last clear.
    Unlocked,
    /// The screen is going off on a still face (the sleep screen): rest and
    /// clear it now, whatever was moving or typed.
    Sleep,
    Screen {
        on: bool,
    },
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Action {
    Waveform(Waveform),
    /// The panel's full flashing refresh.
    Clear,
}

#[derive(Clone, Copy, Debug)]
pub struct Tuning {
    /// How far a press travels before it is a drag, in device pixels.
    pub slop: f32,
    /// The least time between two waveform writes (stock's rule).
    pub min_switch: Duration,
    /// How long `fast` outlasts the last movement.
    pub settle: Duration,
    /// Frames this soon after a tap draw its answer (a page, an app
    /// starting), not motion.
    pub answer: Duration,
    /// How long `text` outlasts the last key.
    pub typing: Duration,
    /// This many frames inside `motion_window` without input is motion
    /// (video, an app animating, keyboard scrolling).
    pub motion_frames: usize,
    /// Frames that start motion. A tap's answer arriving in pieces (a
    /// sheet, then its contents) is a burst of a few, not motion.
    pub motion_start: usize,
    /// Touch draws in `fast` from the press; the panel goes back to rest
    /// once input and what it draws have been still this long.
    pub rest: Duration,
    pub motion_window: Duration,
    /// A frame counts toward motion only if its clients redrew this share
    /// of the screen, or a finger was on it within `touch_motion`: a
    /// spinner, a caret or a ticking clock is not motion.
    pub motion_share: f32,
    pub touch_motion: Duration,
    /// Frames drawn in `fast` before the still screen is cleared: about
    /// ten seconds of paced scrolling, or a few dozen taps' answers.
    pub clear_budget: u32,
    /// How long the screen stays still before an automatic clear.
    pub clear_still: Duration,
    /// The least time between automatic clears.
    pub clear_spacing: Duration,
    /// Clears asked for closer together than this are one clear.
    pub clear_coalesce: Duration,
    /// The least time between clears for a replaced screen; one held back
    /// clears once this has passed.
    pub replace_spacing: Duration,
    /// After a touch, a scroll or typing that drew something, the screen
    /// clears once neither input nor drawing has come for this long, with
    /// the spacing of a replaced screen. Zero turns it off.
    pub idle_clear: Duration,
}

impl Default for Tuning {
    fn default() -> Self {
        Self {
            slop: 12.0,
            min_switch: Duration::from_millis(200),
            settle: Duration::from_millis(350),
            answer: Duration::from_millis(1500),
            typing: Duration::from_millis(1500),
            motion_frames: 4,
            motion_start: 8,
            rest: Duration::from_millis(1500),
            motion_window: Duration::from_millis(300),
            motion_share: 0.3,
            touch_motion: Duration::from_secs(2),
            clear_budget: 200,
            clear_still: Duration::from_secs(3),
            clear_spacing: Duration::from_secs(60),
            clear_coalesce: Duration::from_millis(500),
            replace_spacing: Duration::from_secs(10),
            idle_clear: Duration::from_secs(4),
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
enum Touch {
    Up,
    /// Down at this point, not yet past the slop.
    Down(f32, f32),
    Dragging,
}

#[derive(Debug)]
pub struct Policy {
    tuning: Tuning,
    resting: Waveform,
    auto_clear: bool,
    /// What the panel was last told; nothing before the first poll.
    applied: Option<Waveform>,
    switched_at: Option<Instant>,
    touch: Touch,
    moved_at: Option<Instant>,
    /// The last tap: what it draws is its answer, not motion.
    tapped_at: Option<Instant>,
    /// The last input, or a frame drawn while it was recent.
    busy_at: Option<Instant>,
    typed_at: Option<Instant>,
    frames: VecDeque<Instant>,
    /// What clients redrew for the next frame, as a share of the screen.
    damage: f32,
    /// The last press, drag or release.
    touched_at: Option<Instant>,
    /// The last of a run of frames that is motion.
    animated_at: Option<Instant>,
    /// A waveform switch not yet drawn: the frame that follows it redraws
    /// the switch (the shell's output shader follows the waveform), not
    /// content.
    redraw: Option<Instant>,
    /// The last input or frame.
    active_at: Option<Instant>,
    /// Ghosting since the last clear, in `fast` frames.
    debt: u32,
    cleared_at: Option<Instant>,
    clear_asked: bool,
    /// Most of the screen changed since the last clear.
    replaced: Option<Replacement>,
    usage: Usage,
    screen_on: bool,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
enum Replacement {
    Content,
    Unlock,
}

/// Use of the screen since the last clear.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Usage {
    Unused,
    /// Touched, scrolled or typed on.
    Used,
    /// ... and the panel drew something since.
    Drawn,
}

/// How soon after a switch its redraw is presented.
const REDRAW: Duration = Duration::from_millis(100);

fn within(since: Option<Instant>, span: Duration, now: Instant) -> bool {
    since.is_some_and(|t| now.saturating_duration_since(t) < span)
}

impl Policy {
    pub fn new(tuning: Tuning, resting: Waveform) -> Self {
        Self {
            tuning,
            resting: Self::restable(resting).unwrap_or(Waveform::Quality),
            auto_clear: true,
            applied: None,
            switched_at: None,
            touch: Touch::Up,
            moved_at: None,
            tapped_at: None,
            busy_at: None,
            typed_at: None,
            frames: VecDeque::new(),
            damage: 0.0,
            touched_at: None,
            animated_at: None,
            redraw: None,
            active_at: None,
            debt: 0,
            cleared_at: None,
            clear_asked: false,
            replaced: None,
            usage: Usage::Unused,
            screen_on: true,
        }
    }

    /// Only `quality` and `text` can rest: `clean` flashes on every
    /// return to it and `fast` ghosts.
    fn restable(w: Waveform) -> Option<Waveform> {
        matches!(w, Waveform::Quality | Waveform::Text).then_some(w)
    }

    /// False, and unchanged, for a waveform that cannot rest.
    pub fn set_resting(&mut self, w: Waveform) -> bool {
        let Some(w) = Self::restable(w) else {
            return false;
        };
        self.resting = w;
        true
    }

    pub fn resting(&self) -> Waveform {
        self.resting
    }

    pub fn set_auto_clear(&mut self, on: bool) {
        self.auto_clear = on;
    }

    pub fn applied(&self) -> Option<Waveform> {
        self.applied
    }

    fn typing(&self, now: Instant) -> bool {
        within(self.typed_at, self.tuning.typing, now)
    }

    fn note_use(&mut self, input: Input) {
        self.usage = match (self.usage, input) {
            (Usage::Unused, Input::Press { .. } | Input::Scroll | Input::Key) if self.screen_on => {
                Usage::Used
            }
            (Usage::Used, Input::Frame) => Usage::Drawn,
            (usage, _) => usage,
        };
    }

    pub fn handle(&mut self, input: Input, now: Instant) {
        if !matches!(input, Input::Screen { .. }) {
            self.active_at = Some(now);
        }
        // Keyboard taps stay in text.
        if !self.typing(now)
            && matches!(
                input,
                Input::Press { .. } | Input::Move { .. } | Input::Release | Input::Scroll
            )
        {
            self.busy_at = Some(now);
        }
        self.note_use(input);
        if matches!(
            input,
            Input::Press { .. } | Input::Move { .. } | Input::Release
        ) {
            self.touched_at = Some(now);
        }
        match input {
            Input::Press { x, y } => self.touch = Touch::Down(x, y),
            Input::Move { x, y } => {
                if let Touch::Down(x0, y0) = self.touch {
                    if (x - x0).hypot(y - y0) > self.tuning.slop {
                        self.touch = Touch::Dragging;
                    }
                }
                if self.touch == Touch::Dragging {
                    self.moved_at = Some(now);
                }
            }
            // A tap stays in the waveform it found: switching to fast
            // redraws every grey, and the controller would draw that
            // before the tap's answer.
            Input::Release => {
                match self.touch {
                    Touch::Dragging => self.moved_at = Some(now),
                    Touch::Down(..) => self.tapped_at = Some(now),
                    Touch::Up => {}
                }
                self.touch = Touch::Up;
            }
            Input::Scroll => self.moved_at = Some(now),
            Input::Key => self.typed_at = Some(now),
            Input::Damage { share } => self.damage = self.damage.max(share),
            Input::Frame => self.frame(now),
            Input::Clear => self.clear_asked = self.screen_on,
            Input::Replaced => self.replace(Replacement::Content),
            Input::Unlocked => self.replace(Replacement::Unlock),
            Input::Sleep => {
                self.forget_use();
                self.cleared_at = None;
                self.clear_asked = self.screen_on;
            }
            Input::Screen { on } => {
                self.screen_on = on;
                if !on {
                    self.forget_use();
                    self.clear_asked = false;
                    self.replaced = None;
                }
            }
        }
    }

    fn frame(&mut self, now: Instant) {
        let damage = std::mem::take(&mut self.damage);
        if self.applied == Some(Waveform::Fast) {
            self.debt = self.debt.saturating_add(1);
        }
        if self
            .redraw
            .take()
            .is_some_and(|t| within(Some(t), REDRAW, now))
        {
            return;
        }
        if within(self.busy_at, self.tuning.rest, now) {
            self.busy_at = Some(now);
        }
        // Frames while a finger is down or a gesture settles draw
        // what it did, which its own settle covers; only frames
        // after it are content changing by itself.
        if self.touch != Touch::Up
            || within(self.moved_at, self.tuning.settle, now)
            || within(self.tapped_at, self.tuning.answer, now)
        {
            self.frames.clear();
            return;
        }
        if damage < self.tuning.motion_share
            && !within(self.touched_at, self.tuning.touch_motion, now)
        {
            return;
        }
        let window = self.tuning.motion_window;
        while self
            .frames
            .front()
            .is_some_and(|t| now.saturating_duration_since(*t) >= window)
        {
            self.frames.pop_front();
        }
        self.frames.push_back(now);
        let needed = if self.applied == Some(Waveform::Fast) {
            self.tuning.motion_frames
        } else {
            self.tuning.motion_start
        };
        if self.frames.len() >= needed {
            self.animated_at = Some(now);
        }
    }

    /// The screen goes to sleep or off: what was moving or typed is over.
    fn forget_use(&mut self) {
        self.touch = Touch::Up;
        self.moved_at = None;
        self.tapped_at = None;
        self.busy_at = None;
        self.typed_at = None;
        self.frames.clear();
        self.animated_at = None;
        self.usage = Usage::Unused;
    }

    /// The waveform this moment calls for. While typing, content that
    /// changes by itself (a list filtering as the user types) stays in
    /// `text`: only a finger or a scroll goes fast.
    pub fn want(&self, now: Instant) -> Waveform {
        let typing = self.typing(now);
        let moving = self.touch == Touch::Dragging
            || within(self.moved_at, self.tuning.settle, now)
            || (!typing && within(self.animated_at, self.tuning.settle, now));
        if moving {
            Waveform::Fast
        } else if typing {
            Waveform::Text
        } else if self.touch != Touch::Up || within(self.busy_at, self.tuning.rest, now) {
            Waveform::Fast
        } else {
            self.resting
        }
    }

    fn switch_ready(&self, now: Instant) -> bool {
        !within(self.switched_at, self.tuning.min_switch, now)
    }

    fn still_for(&self, now: Instant) -> Duration {
        self.active_at
            .map_or(Duration::MAX, |t| now.saturating_duration_since(t))
    }

    fn auto_clear_due(&self, now: Instant) -> bool {
        self.auto_clear
            && self.debt >= self.tuning.clear_budget
            && self.still_for(now) >= self.tuning.clear_still
            && !within(self.cleared_at, self.tuning.clear_spacing, now)
    }

    fn replace_clear_due(&self, now: Instant) -> bool {
        self.auto_clear
            && self.still_for(now) >= self.tuning.rest
            && match self.replaced {
                None => false,
                Some(Replacement::Unlock) => true,
                Some(Replacement::Content) => {
                    !within(self.cleared_at, self.tuning.replace_spacing, now)
                }
            }
    }

    /// An unlock outranks a plain replacement until the clear.
    fn replace(&mut self, what: Replacement) {
        if self.screen_on {
            self.replaced = self.replaced.max(Some(what));
        }
    }

    fn idle_clear_due(&self, now: Instant) -> bool {
        self.auto_clear
            && self.usage == Usage::Drawn
            && !self.tuning.idle_clear.is_zero()
            && self.still_for(now) >= self.tuning.idle_clear
            && !within(self.cleared_at, self.tuning.replace_spacing, now)
    }

    /// What to do now. Clears happen only at rest, so the panel's restore
    /// after the clear lands on the resting waveform.
    pub fn poll(&mut self, now: Instant) -> Vec<Action> {
        let mut actions = Vec::new();
        if !self.screen_on {
            return actions;
        }
        let want = self.want(now);
        if self.applied != Some(want) && self.switch_ready(now) {
            self.applied = Some(want);
            self.switched_at = Some(now);
            self.redraw = Some(now);
            actions.push(Action::Waveform(want));
        }
        let at_rest = want == self.resting && self.applied == Some(want) && self.touch == Touch::Up;
        let asked = self.clear_asked && !within(self.cleared_at, self.tuning.clear_coalesce, now);
        if at_rest
            && (asked
                || self.replace_clear_due(now)
                || self.idle_clear_due(now)
                || self.auto_clear_due(now))
        {
            self.clear_asked = false;
            self.replaced = None;
            self.usage = Usage::Unused;
            self.debt = 0;
            self.cleared_at = Some(now);
            self.switched_at = Some(now);
            actions.push(Action::Clear);
        }
        actions
    }

    /// When `poll` may next have something to do, if no input comes first.
    pub fn deadline(&self, now: Instant) -> Option<Instant> {
        let t = &self.tuning;
        let after = |since: Option<Instant>, span: Duration| since.map(|s| s + span);
        let mut candidates = vec![
            after(self.moved_at, t.settle),
            after(self.animated_at, t.settle),
            after(self.typed_at, t.typing),
            after(self.busy_at, t.rest),
        ];
        if self.applied != Some(self.want(now)) {
            candidates.push(after(self.switched_at, t.min_switch));
        }
        if self.clear_asked {
            candidates.push(after(self.cleared_at, t.clear_coalesce));
            candidates.push(after(self.switched_at, t.min_switch));
        }
        if self.auto_clear && self.debt >= t.clear_budget {
            candidates.push(after(self.active_at, t.clear_still));
            candidates.push(after(self.cleared_at, t.clear_spacing));
        }
        if self.auto_clear && self.usage == Usage::Drawn && !t.idle_clear.is_zero() {
            candidates.push(after(self.active_at, t.idle_clear));
            candidates.push(after(self.cleared_at, t.replace_spacing));
            candidates.push(after(self.switched_at, t.min_switch));
        }
        if self.auto_clear && self.replaced.is_some() {
            candidates.push(after(self.active_at, t.rest));
            candidates.push(after(self.cleared_at, t.replace_spacing));
            candidates.push(after(self.switched_at, t.min_switch));
        }
        candidates.into_iter().flatten().filter(|d| *d > now).min()
    }
}

/// How long the next frame waits so content changes no faster than the
/// panel can finish them: `period` after the previous frame began. The
/// first frame after a pause goes at once.
pub fn pace(since_last_frame: Duration, period: Duration) -> Duration {
    period.saturating_sub(since_last_frame)
}

/// How long a drive that takes `warm` at 20 °C takes at `celsius`: ink
/// slows in the cold, about twofold for each 10 °C. Unknown is warm, and
/// below 0 °C counts as 0 °C.
pub fn cold_drive(warm: Duration, celsius: Option<i32>) -> Duration {
    let c = celsius.map_or(20, |c| c.clamp(0, 20));
    warm.mul_f64(2f64.powf(f64::from(20 - c) / 10.0))
}

/// `vblanks` frames of the link at `refresh_hz`; zero for either zero.
/// The stock CPLD latches a frame only once scanout has held it for 13
/// vblanks, so a hold of at least that lets a moving scene reach the ink.
pub fn frame_period(vblanks: u32, refresh_hz: f64) -> Duration {
    if vblanks == 0 || refresh_hz <= 0.0 {
        return Duration::ZERO;
    }
    Duration::from_secs_f64(f64::from(vblanks) / refresh_hz)
}

#[cfg(test)]
mod tests {
    use super::*;

    const MS: Duration = Duration::from_millis(1);

    struct Clock {
        start: Instant,
        now: u64,
        policy: Policy,
    }

    impl Clock {
        fn new() -> Self {
            let mut c = Self {
                start: Instant::now(),
                now: 0,
                policy: Policy::new(Tuning::default(), Waveform::Quality),
            };
            // The first poll tells the panel the resting waveform.
            assert_eq!(c.poll(0), vec![Action::Waveform(Waveform::Quality)]);
            c
        }

        /// A frame whose clients redrew the whole screen.
        fn drawn(&mut self, ms: u64) -> Vec<Action> {
            self.policy
                .handle(Input::Damage { share: 1.0 }, self.at(ms));
            self.input(ms, Input::Frame)
        }

        fn at(&self, ms: u64) -> Instant {
            self.start + Duration::from_millis(ms)
        }

        fn input(&mut self, ms: u64, input: Input) -> Vec<Action> {
            self.now = ms;
            let now = self.at(ms);
            self.policy.handle(input, now);
            self.policy.poll(now)
        }

        fn poll(&mut self, ms: u64) -> Vec<Action> {
            self.now = ms;
            let now = self.at(ms);
            self.policy.poll(now)
        }

        /// Polls at every deadline up to `ms`, as the shell's thread does.
        fn run_until(&mut self, ms: u64) -> Vec<(u64, Action)> {
            let mut seen = Vec::new();
            let end = self.at(ms);
            while let Some(d) = self.policy.deadline(self.at(self.now)) {
                if d > end {
                    break;
                }
                self.now = u64::try_from((d - self.start).as_millis()).unwrap_or(u64::MAX);
                let t = self.now;
                seen.extend(self.policy.poll(d).into_iter().map(|a| (t, a)));
            }
            self.now = ms;
            seen
        }
    }

    const FAST: Action = Action::Waveform(Waveform::Fast);
    const TEXT: Action = Action::Waveform(Waveform::Text);
    const QUALITY: Action = Action::Waveform(Waveform::Quality);
    const NONE: [Action; 0] = [];

    // Quality takes seconds to show on a cold panel: a touch draws in
    // fast from the press, and quality is one pass once all is still.
    #[test]
    fn a_tap_draws_fast_and_rests_once_still() {
        let mut c = Clock::new();
        assert_eq!(c.input(1000, Input::Press { x: 10.0, y: 10.0 }), vec![FAST]);
        assert_eq!(c.input(1004, Input::Move { x: 14.0, y: 12.0 }), NONE);
        assert_eq!(c.input(1080, Input::Release), NONE);
        // Its answer (an app starting, its page arriving) stays in fast.
        for ms in (1090..2560).step_by(16) {
            assert_eq!(c.input(ms, Input::Frame), NONE, "{ms}");
        }
        assert_eq!(c.run_until(5000), vec![(4046, QUALITY)]);
    }

    #[test]
    fn frames_long_after_a_tap_are_motion() {
        let mut c = Clock::new();
        assert_eq!(c.input(1000, Input::Press { x: 10.0, y: 10.0 }), vec![FAST]);
        assert_eq!(c.input(1080, Input::Release), NONE);
        assert_eq!(c.run_until(2590), vec![(2580, QUALITY)]);
        // A video it started.
        let drawn: Vec<Action> = (2600..2800)
            .step_by(16)
            .flat_map(|ms| c.input(ms, Input::Frame))
            .collect();
        assert_eq!(drawn, vec![FAST]);
    }

    #[test]
    fn a_drag_stays_fast_and_rests_on_quality_once_still() {
        let mut c = Clock::new();
        assert_eq!(c.input(1000, Input::Press { x: 0.0, y: 0.0 }), vec![FAST]);
        assert_eq!(c.input(1016, Input::Move { x: 0.0, y: 10.0 }), NONE);
        assert_eq!(c.input(1032, Input::Move { x: 0.0, y: 20.0 }), NONE);
        for step in 3..=10u8 {
            let ms = 1000 + 16 * u64::from(step);
            let y = f32::from(step) * 10.0;
            assert_eq!(c.input(ms, Input::Move { x: 0.0, y }), NONE);
        }
        assert_eq!(c.input(1200, Input::Release), NONE);
        assert_eq!(c.policy.want(c.at(1200 + 1499)), Waveform::Fast);
        assert_eq!(c.run_until(3000), vec![(2700, QUALITY)]);
        // Nothing more happens: the screen holds its picture.
        assert_eq!(c.policy.deadline(c.at(3000)), None);
    }

    #[test]
    fn a_scroll_goes_fast() {
        let mut c = Clock::new();
        assert_eq!(c.input(500, Input::Scroll), vec![FAST]);
        assert_eq!(c.run_until(3000), vec![(2000, QUALITY)]);
    }

    #[test]
    fn typing_holds_text_and_keyboard_taps_stay_in_it() {
        let mut c = Clock::new();
        assert_eq!(c.input(1000, Input::Key), vec![TEXT]);
        // A tap on the on-screen keyboard: the press does not go fast.
        assert_eq!(c.input(1300, Input::Press { x: 50.0, y: 700.0 }), NONE);
        assert_eq!(c.input(1310, Input::Key), NONE);
        assert_eq!(c.input(1380, Input::Release), NONE);
        assert_eq!(c.run_until(5000), vec![(2810, QUALITY)]);
    }

    #[test]
    fn the_first_keyboard_tap_switches_to_text() {
        let mut c = Clock::new();
        assert_eq!(
            c.input(1000, Input::Press { x: 50.0, y: 700.0 }),
            vec![FAST]
        );
        assert_eq!(c.input(1005, Input::Key), NONE);
        assert_eq!(c.input(1060, Input::Release), NONE);
        assert_eq!(c.run_until(5000), vec![(1200, TEXT), (2505, QUALITY)]);
    }

    #[test]
    fn a_drag_while_typing_still_goes_fast() {
        let mut c = Clock::new();
        assert_eq!(c.input(1000, Input::Key), vec![TEXT]);
        assert_eq!(c.input(1300, Input::Press { x: 0.0, y: 300.0 }), NONE);
        assert_eq!(c.input(1320, Input::Move { x: 0.0, y: 260.0 }), vec![FAST]);
    }

    #[test]
    fn switches_are_rate_limited_not_dropped() {
        let mut c = Clock::new();
        assert_eq!(c.input(1000, Input::Key), vec![TEXT]);
        // A scroll 50 ms later waits out the 200 ms limit.
        assert_eq!(c.input(1050, Input::Scroll), NONE);
        assert_eq!(c.run_until(1300), vec![(1200, FAST)]);
    }

    #[test]
    fn frames_without_input_are_motion() {
        let mut c = Clock::new();
        for ms in (1000..1100).step_by(16) {
            assert_eq!(c.drawn(ms), NONE);
        }
        assert_eq!(c.drawn(1112), vec![FAST]);
        assert_eq!(c.run_until(2000), vec![(1462, QUALITY)]);
    }

    // A spinner, a caret, a ticking clock: small redraws are not motion.
    #[test]
    fn small_redraws_without_a_touch_are_not_motion() {
        let mut c = Clock::new();
        for ms in (1000..3000).step_by(16) {
            c.policy.handle(Input::Damage { share: 0.02 }, c.at(ms));
            assert_eq!(c.input(ms, Input::Frame), NONE, "{ms}");
        }
        assert_eq!(c.run_until(5000), vec![]);
    }

    // Within 2 s of a touch any redraw is motion: what the finger started.
    #[test]
    fn small_redraws_soon_after_a_touch_are_motion() {
        let mut c = Clock::new();
        assert_eq!(c.input(1000, Input::Press { x: 0.0, y: 0.0 }), vec![FAST]);
        assert_eq!(c.input(1080, Input::Release), NONE);
        assert_eq!(c.run_until(2600), vec![(2580, QUALITY)]);
        let mut seen = Vec::new();
        for ms in (2700..2830).step_by(16) {
            c.policy.handle(Input::Damage { share: 0.02 }, c.at(ms));
            seen.extend(c.input(ms, Input::Frame));
        }
        assert_eq!(seen, vec![FAST]);
    }

    // Opening a sheet: the sheet, its contents, a late icon.
    #[test]
    fn a_burst_of_a_few_frames_is_not_motion() {
        let mut c = Clock::new();
        for ms in [1000, 1002, 1116, 1135, 1187, 1294] {
            assert_eq!(c.input(ms, Input::Frame), NONE);
        }
        assert_eq!(c.run_until(3000), vec![]);
    }

    // Paced to 20 Hz in fast, a video stays motion.
    #[test]
    fn paced_frames_keep_motion_going() {
        let mut c = Clock::new();
        for ms in (1000..1100).step_by(16) {
            assert_eq!(c.drawn(ms), NONE);
        }
        assert_eq!(c.drawn(1112), vec![FAST]);
        for ms in (1200..3000).step_by(50) {
            assert_eq!(c.drawn(ms), NONE, "{ms}");
        }
    }

    #[test]
    fn content_changing_while_typing_stays_in_text() {
        let mut c = Clock::new();
        assert_eq!(c.input(1000, Input::Key), vec![TEXT]);
        // The search results redraw for 200 ms after each key.
        for key in 0..3u64 {
            let at = 1000 + 400 * key;
            c.policy.handle(Input::Key, c.at(at));
            for f in 1..=12 {
                assert!(c.input(at + 16 * f, Input::Frame).is_empty(), "{at} {f}");
            }
        }
        assert_eq!(c.policy.want(c.at(2300)), Waveform::Text);
        assert_eq!(c.run_until(5000), vec![(3300, QUALITY)]);
    }

    #[test]
    fn frames_go_fast_again_once_typing_ends() {
        let mut c = Clock::new();
        assert_eq!(c.input(1000, Input::Key), vec![TEXT]);
        assert_eq!(c.run_until(2600), vec![(2500, QUALITY)]);
        for ms in (2700..2800).step_by(16) {
            assert_eq!(c.drawn(ms), NONE);
        }
        assert_eq!(c.drawn(2812), vec![FAST]);
    }

    // The settle runs from the last frame of content: the frame that only
    // redraws the switch to the resting waveform starts no new motion.
    #[test]
    fn the_redraw_of_a_switch_is_not_motion() {
        let mut c = Clock::new();
        for ms in [986, 994, 1002, 1010, 1018, 1026, 1033] {
            assert_eq!(c.drawn(ms), NONE);
        }
        assert_eq!(c.drawn(1050), vec![FAST]);
        // The switch to fast redraws: not content.
        assert_eq!(c.drawn(1066), NONE);
        for ms in [1360, 1380, 1390] {
            assert_eq!(c.drawn(ms), NONE);
        }
        assert_eq!(c.run_until(1400), vec![(1400, QUALITY)]);
        // The switch back's redraw would be a fourth frame in the window.
        assert_eq!(c.drawn(1410), NONE);
        assert_eq!(c.policy.applied(), Some(Waveform::Quality));
    }

    // A swipe's own frames (the page cut, the press going away) rest
    // with it, once they stop.
    #[test]
    fn frames_a_gesture_draws_rest_with_it() {
        let mut c = Clock::new();
        assert_eq!(c.input(1000, Input::Press { x: 0.0, y: 0.0 }), vec![FAST]);
        assert_eq!(c.input(1050, Input::Move { x: 40.0, y: 0.0 }), NONE);
        c.policy.handle(Input::Frame, c.at(1050));
        c.policy
            .handle(Input::Move { x: 100.0, y: 0.0 }, c.at(1100));
        c.policy.handle(Input::Frame, c.at(1100));
        assert_eq!(c.input(1200, Input::Release), NONE);
        for ms in [1210, 1240, 1270, 1300, 1330] {
            assert_eq!(c.input(ms, Input::Frame), NONE);
        }
        assert_eq!(c.run_until(3000), vec![(2830, QUALITY)]);
    }

    #[test]
    fn sparse_frames_are_not_motion() {
        let mut c = Clock::new();
        for ms in [1000, 1200, 1400, 1600, 60_000] {
            assert_eq!(c.input(ms, Input::Frame), NONE);
        }
    }

    #[test]
    fn idle_clear_after_enough_fast_frames_and_a_still_screen() {
        let mut c = Clock::new();
        assert_eq!(c.input(1000, Input::Scroll), vec![FAST]);
        // Thirty seconds of paced scrolling: 600 frames at 20 Hz.
        let mut ms = 1000;
        for _ in 0..600 {
            ms += 50;
            c.policy.handle(Input::Scroll, c.at(ms));
            c.policy.handle(Input::Frame, c.at(ms));
            assert_eq!(c.policy.poll(c.at(ms)), NONE);
        }
        // Rests 1.5 s after, clears once the screen has been still 3 s.
        assert_eq!(
            c.run_until(60_000),
            vec![(32_500, QUALITY), (34_000, Action::Clear)]
        );
        assert_eq!(c.policy.deadline(c.at(60_000)), None);
    }

    #[test]
    fn a_short_scroll_clears_once_idle() {
        let mut c = Clock::new();
        assert_eq!(c.input(1000, Input::Scroll), vec![FAST]);
        for i in 1..=10u64 {
            c.policy.handle(Input::Frame, c.at(1000 + 50 * i));
        }
        assert_eq!(
            c.run_until(60_000),
            vec![(3000, QUALITY), (5500, Action::Clear)]
        );
        assert_eq!(c.policy.deadline(c.at(60_000)), None);
    }

    #[test]
    fn a_tap_that_drew_clears_once_idle() {
        let mut c = Clock::new();
        assert_eq!(c.input(1000, Input::Press { x: 0.0, y: 0.0 }), vec![FAST]);
        assert_eq!(c.input(1080, Input::Release), NONE);
        assert_eq!(c.input(1200, Input::Frame), NONE);
        assert_eq!(c.input(1500, Input::Frame), NONE);
        assert_eq!(
            c.run_until(10_000),
            vec![(3000, QUALITY), (5500, Action::Clear)]
        );
    }

    #[test]
    fn a_touch_that_drew_nothing_does_not_clear() {
        let mut c = Clock::new();
        assert_eq!(c.input(1000, Input::Press { x: 0.0, y: 0.0 }), vec![FAST]);
        assert_eq!(c.input(1080, Input::Release), NONE);
        assert_eq!(c.run_until(30_000), vec![(2580, QUALITY)]);
    }

    #[test]
    fn drawing_without_use_does_not_idle_clear() {
        let mut c = Clock::new();
        // A notification arriving, the clock turning.
        for ms in [1000, 1050, 61_000] {
            assert_eq!(c.input(ms, Input::Frame), NONE);
        }
        assert_eq!(c.run_until(120_000), vec![]);
    }

    // Any touch puts a pending clear back: it never lands in front of
    // the touch's answer.
    #[test]
    fn a_touch_puts_the_idle_clear_back() {
        let mut c = Clock::new();
        assert_eq!(c.input(1000, Input::Scroll), vec![FAST]);
        assert_eq!(c.input(1050, Input::Frame), NONE);
        assert_eq!(c.run_until(4000), vec![(2500, QUALITY)]);
        assert_eq!(c.input(4000, Input::Press { x: 0.0, y: 0.0 }), vec![FAST]);
        assert_eq!(c.input(4080, Input::Release), NONE);
        assert_eq!(c.input(4200, Input::Frame), NONE);
        assert_eq!(
            c.run_until(20_000),
            vec![(5700, QUALITY), (8200, Action::Clear)]
        );
    }

    #[test]
    fn typing_clears_once_idle() {
        let mut c = Clock::new();
        assert_eq!(c.input(1000, Input::Key), vec![TEXT]);
        assert_eq!(c.input(1020, Input::Frame), NONE);
        assert_eq!(c.input(1300, Input::Key), NONE);
        assert_eq!(c.input(1320, Input::Frame), NONE);
        assert_eq!(
            c.run_until(10_000),
            vec![(2800, QUALITY), (5320, Action::Clear)]
        );
    }

    #[test]
    fn interaction_idle_clears_are_spaced() {
        let mut c = Clock::new();
        assert_eq!(c.input(1000, Input::Scroll), vec![FAST]);
        assert_eq!(c.input(1050, Input::Frame), NONE);
        assert_eq!(
            c.run_until(6000),
            vec![(2500, QUALITY), (5050, Action::Clear)]
        );
        assert_eq!(c.input(6000, Input::Scroll), vec![FAST]);
        assert_eq!(c.input(6050, Input::Frame), NONE);
        // Idle from 10.05 s; the last clear was at 5.05 s.
        assert_eq!(
            c.run_until(30_000),
            vec![(7500, QUALITY), (15_050, Action::Clear)]
        );
    }

    #[test]
    fn no_idle_clear_when_off() {
        let mut c = Clock::new();
        c.policy.set_auto_clear(false);
        assert_eq!(c.input(1000, Input::Scroll), vec![FAST]);
        assert_eq!(c.input(1050, Input::Frame), NONE);
        assert_eq!(c.run_until(30_000), vec![(2500, QUALITY)]);

        let mut c = Clock::new();
        c.policy.tuning.idle_clear = Duration::ZERO;
        assert_eq!(c.input(1000, Input::Scroll), vec![FAST]);
        assert_eq!(c.input(1050, Input::Frame), NONE);
        assert_eq!(c.run_until(30_000), vec![(2500, QUALITY)]);
    }

    #[test]
    fn a_minute_of_short_scrolls_clears_once_still() {
        let mut c = Clock::new();
        let mut ms = 0;
        // A minute of swipes, taps and short scrolls, a few seconds apart.
        for _ in 0..12 {
            ms += 3000;
            assert_eq!(c.input(ms, Input::Scroll), vec![FAST]);
            for _ in 0..40 {
                ms += 50;
                c.policy.handle(Input::Scroll, c.at(ms));
                c.policy.handle(Input::Frame, c.at(ms));
            }
            assert_eq!(c.run_until(ms + 2000), vec![(ms + 1500, QUALITY)]);
            ms += 2000;
        }
        assert_eq!(c.run_until(ms + 120_000), vec![(ms + 1000, Action::Clear)]);
    }

    #[test]
    fn a_ticking_clock_never_clears() {
        let mut c = Clock::new();
        c.policy.debt = 199;
        for minute in 1..=60u64 {
            assert_eq!(c.input(minute * 60_000, Input::Frame), NONE);
        }
        assert_eq!(c.run_until(4_000_000), vec![]);
    }

    #[test]
    fn typing_never_clears() {
        let mut c = Clock::new();
        c.policy.debt = 1000;
        assert_eq!(c.input(1000, Input::Key), vec![TEXT]);
        let mut ms = 1000;
        for _ in 0..40 {
            ms += 400;
            assert_eq!(c.input(ms, Input::Key), NONE);
        }
        // The clear waits until typing has stopped and the screen is still.
        assert_eq!(
            c.run_until(ms + 5000),
            vec![(ms + 1500, QUALITY), (ms + 3000, Action::Clear)]
        );
    }

    #[test]
    fn idle_clears_are_spaced() {
        let mut c = Clock::new();
        c.policy.debt = 1000;
        assert_eq!(c.input(10, Input::Frame), NONE);
        assert_eq!(c.run_until(3100), vec![(3010, Action::Clear)]);
        c.policy.debt = 1000;
        assert_eq!(c.input(4000, Input::Frame), NONE);
        // Still since 4 s, but the last clear was at 3.01 s.
        assert_eq!(c.run_until(200_000), vec![(63_010, Action::Clear)]);
    }

    // An app opening, Home, unlock: the clear follows the answer's rest.
    #[test]
    fn a_replaced_screen_clears_once_it_rests() {
        let mut c = Clock::new();
        assert_eq!(c.input(1000, Input::Press { x: 0.0, y: 0.0 }), vec![FAST]);
        assert_eq!(c.input(1080, Input::Release), NONE);
        assert_eq!(c.input(1100, Input::Replaced), NONE);
        for ms in (1120..1800).step_by(50) {
            assert_eq!(c.input(ms, Input::Frame), NONE, "{ms}");
        }
        assert_eq!(
            c.run_until(10_000),
            vec![(3270, QUALITY), (3270, Action::Clear)]
        );
        assert_eq!(c.policy.deadline(c.at(10_000)), None);
    }

    // An app opened without a touch (D-Bus, a notification): the clear
    // waits for what it draws.
    #[test]
    fn a_replaced_screen_without_a_touch_waits_for_its_frames() {
        let mut c = Clock::new();
        assert_eq!(c.input(1000, Input::Replaced), NONE);
        assert_eq!(c.input(1400, Input::Frame), NONE);
        assert_eq!(c.input(1700, Input::Frame), NONE);
        assert_eq!(c.run_until(10_000), vec![(3200, Action::Clear)]);
    }

    #[test]
    fn replaced_clears_are_spaced_not_dropped() {
        let mut c = Clock::new();
        assert_eq!(c.input(1000, Input::Replaced), NONE);
        assert_eq!(c.run_until(3000), vec![(2500, Action::Clear)]);
        // Back Home 3 s later: its clear waits out the spacing.
        assert_eq!(c.input(5500, Input::Replaced), NONE);
        assert_eq!(c.run_until(20_000), vec![(12_500, Action::Clear)]);
    }

    // Woken and unlocked soon after the sleep screen's clear: no waiting
    // out the spacing with the lock screen's ghosts up.
    #[test]
    fn an_unlock_clears_once_it_rests_whatever_the_spacing() {
        let mut c = Clock::new();
        assert_eq!(c.input(1000, Input::Sleep), vec![Action::Clear]);
        assert_eq!(c.input(2000, Input::Unlocked), NONE);
        assert_eq!(c.input(2300, Input::Frame), NONE);
        // An app switch on the way doesn't make it wait.
        assert_eq!(c.input(2400, Input::Replaced), NONE);
        assert_eq!(c.run_until(10_000), vec![(3900, Action::Clear)]);
        // The next plain replacement keeps the spacing again.
        assert_eq!(c.input(5000, Input::Replaced), NONE);
        assert_eq!(c.run_until(20_000), vec![(13_900, Action::Clear)]);
    }

    #[test]
    fn an_unlock_while_off_or_without_auto_clear_does_not_clear() {
        let mut c = Clock::new();
        assert_eq!(c.input(1000, Input::Screen { on: false }), NONE);
        assert_eq!(c.input(1100, Input::Unlocked), NONE);
        assert_eq!(c.input(2000, Input::Screen { on: true }), NONE);
        assert_eq!(c.run_until(20_000), vec![]);
        c.policy.set_auto_clear(false);
        assert_eq!(c.input(21_000, Input::Unlocked), NONE);
        assert_eq!(c.run_until(60_000), vec![]);
    }

    #[test]
    fn a_replaced_screen_while_off_or_without_auto_clear_does_not_clear() {
        let mut c = Clock::new();
        assert_eq!(c.input(1000, Input::Screen { on: false }), NONE);
        assert_eq!(c.input(1100, Input::Replaced), NONE);
        assert_eq!(c.input(2000, Input::Screen { on: true }), NONE);
        assert_eq!(c.run_until(20_000), vec![]);
        c.policy.set_auto_clear(false);
        assert_eq!(c.input(21_000, Input::Replaced), NONE);
        assert_eq!(c.run_until(60_000), vec![]);
    }

    #[test]
    fn auto_clear_off_never_clears_by_itself() {
        let mut c = Clock::new();
        c.policy.set_auto_clear(false);
        c.policy.debt = 1000;
        assert_eq!(c.run_until(60_000), vec![]);
        assert_eq!(c.input(61_000, Input::Clear), vec![Action::Clear]);
    }

    #[test]
    fn an_asked_clear_waits_for_rest() {
        let mut c = Clock::new();
        // The refresh tile is a tap: the clear waits for the panel to rest.
        assert_eq!(c.input(1000, Input::Press { x: 0.0, y: 0.0 }), vec![FAST]);
        assert_eq!(c.input(1040, Input::Clear), NONE);
        assert_eq!(c.input(1080, Input::Release), NONE);
        assert_eq!(
            c.run_until(3000),
            vec![(2580, QUALITY), (2580, Action::Clear)]
        );
    }

    #[test]
    fn asked_clears_coalesce() {
        let mut c = Clock::new();
        assert_eq!(c.input(1000, Input::Clear), vec![Action::Clear]);
        assert_eq!(c.input(1100, Input::Clear), NONE);
        assert_eq!(c.run_until(3000), vec![(1500, Action::Clear)]);
    }

    #[test]
    fn never_clean() {
        let mut c = Clock::new();
        assert!(!c.policy.set_resting(Waveform::Clean));
        assert!(!c.policy.set_resting(Waveform::Fast));
        assert_eq!(c.policy.resting(), Waveform::Quality);
        assert!(c.policy.set_resting(Waveform::Text));
        assert_eq!(c.poll(1000), vec![TEXT]);
        assert_eq!(
            Policy::new(Tuning::default(), Waveform::Clean).resting(),
            Waveform::Quality
        );
    }

    #[test]
    fn nothing_is_written_while_the_screen_is_off() {
        let mut c = Clock::new();
        assert_eq!(c.input(1000, Input::Screen { on: false }), NONE);
        assert_eq!(c.input(1100, Input::Scroll), NONE);
        assert_eq!(c.input(1200, Input::Clear), NONE);
        assert_eq!(c.input(5000, Input::Screen { on: true }), vec![]);
        assert_eq!(c.run_until(6000), vec![]);
    }

    #[test]
    fn the_sleep_screen_rests_and_clears_at_once() {
        let mut c = Clock::new();
        assert_eq!(c.input(1000, Input::Scroll), vec![FAST]);
        assert_eq!(c.input(1060, Input::Key), NONE);
        assert_eq!(c.input(1100, Input::Clear), NONE);
        assert_eq!(c.input(1300, Input::Sleep), vec![QUALITY, Action::Clear]);
        // One just cleared does not hold the next back.
        assert_eq!(c.input(1400, Input::Sleep), vec![Action::Clear]);
        assert_eq!(c.input(2000, Input::Screen { on: false }), NONE);
        assert_eq!(c.input(2100, Input::Sleep), NONE);
    }

    #[test]
    fn names_round_trip() {
        for w in [
            Waveform::Quality,
            Waveform::Clean,
            Waveform::Text,
            Waveform::Fast,
        ] {
            assert_eq!(Waveform::parse(w.name()), Some(w));
        }
        assert_eq!(Waveform::parse("fast\n"), Some(Waveform::Fast));
        assert_eq!(Waveform::parse("A2"), None);
    }

    #[test]
    fn pacing_holds_frames_to_the_period() {
        let period = 50 * MS;
        assert_eq!(pace(16 * MS, period), 34 * MS);
        assert_eq!(pace(50 * MS, period), Duration::ZERO);
        assert_eq!(pace(Duration::from_secs(3), period), Duration::ZERO);
    }

    #[test]
    fn a_frame_holds_for_its_vblanks() {
        let period = frame_period(16, 60.0);
        assert_eq!(period.as_micros(), 266_666);
        assert!(period > frame_period(12, 60.0));
        assert_eq!(
            pace(frame_period(1, 60.0), period).as_micros(),
            frame_period(15, 60.0).as_micros()
        );
        assert_eq!(frame_period(0, 60.0), Duration::ZERO);
        assert_eq!(frame_period(16, 0.0), Duration::ZERO);
    }

    #[test]
    fn a_burst_of_frames_reaches_the_panel_at_the_hold() {
        // A swipe draws every vblank; held, each frame stays 16.
        let period = frame_period(16, 60.0);
        let vblank = frame_period(1, 60.0);
        let mut now = Duration::ZERO;
        let mut began = Vec::new();
        let mut last: Option<Duration> = None;
        while now < Duration::from_secs(2) {
            if let Some(prev) = last {
                now += pace(now.saturating_sub(prev), period);
            }
            began.push(now);
            last = Some(now);
            now += vblank;
        }
        assert!(began
            .windows(2)
            .all(|w| w[1].saturating_sub(w[0]) >= period));
        // The first at once, then one every 16 vblanks.
        assert_eq!(began.len(), 9);
    }

    #[test]
    fn the_cold_lengthens_a_drive() {
        let warm = Duration::from_millis(1400);
        assert_eq!(cold_drive(warm, None), warm);
        assert_eq!(cold_drive(warm, Some(25)), warm);
        // The MP01's panel read 11 °C on the morning its sleep face went black.
        assert!(cold_drive(warm, Some(11)) >= Duration::from_millis(2600));
        assert_eq!(cold_drive(warm, Some(0)), warm * 4);
        assert_eq!(cold_drive(warm, Some(-10)), warm * 4);
    }
}
