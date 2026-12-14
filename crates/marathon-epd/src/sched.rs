//! When the TCON loop runs: the LTPO-like idle and ramp.
//!
//! The loop ticks at the panel rate only while some pixel is in transition (or owes a grey it
//! may now start). Once the engine reports idle and nothing new arrived, one drain frame goes
//! out and the loop stops: no ticks, no frames. After `hold_off` frames without input the link
//! goes off too (CRTC inactive, bridge kept powered). Input wakes everything at once, before the
//! first changed frame exists; damage restarts the loop on the next vblank. Time is counted in
//! panel frames so the policy is testable without a clock.
//!
//! Doze (the display going off) finishes every transition in flight with all pixels frozen,
//! commits one frame that drives nothing, and only then turns the link off. Content changes
//! while dozing do not wake the panel; input does.

use crate::engine::Stats;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Action {
    /// Run the engine and commit its frame. `quiet_bonus` is the number of frames slept since
    /// the loop last ran, for the engine's quiet counters; `freeze` freezes every pixel
    /// (`Params::freeze`).
    Tick { quiet_bonus: u32, freeze: bool },
    /// Commit one frame that drives nothing and lets the bridge drop the panel rails, then stop.
    Drain,
    /// Nothing to do this vblank (the caller should not even be waiting for vblanks).
    Sleep,
    /// Turn the link off now.
    LinkOff,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum State {
    Running,
    Draining,
    Stopped {
        at: u64,
    },
    LinkOff {
        at: u64,
    },
    /// Finishing transitions before the display goes off.
    Dozing,
    DozeDrain,
    DozeOff,
}

#[derive(Debug)]
pub struct Scheduler {
    state: State,
    dirty: bool,
    slept: u64,
    dozed: bool,
    pub hold_off: u64,
}

impl Scheduler {
    pub fn new(hold_off: u64) -> Self {
        Self {
            state: State::LinkOff { at: 0 },
            dirty: false,
            slept: 0,
            dozed: false,
            hold_off,
        }
    }

    pub fn running(&self) -> bool {
        matches!(
            self.state,
            State::Running | State::Draining | State::Dozing | State::DozeDrain | State::DozeOff
        )
    }

    /// While not running: the frame at which [`vblank`](Self::vblank) has something to do
    /// (turn the link off), if any.
    pub fn deadline(&self) -> Option<u64> {
        match self.state {
            State::Stopped { at } => Some(at.saturating_add(self.hold_off)),
            _ => None,
        }
    }

    /// New target content (or a change of `allow_grey`). Returns true if the link must be turned
    /// on first. Ignored while dozing.
    pub fn damage(&mut self, now: u64) -> bool {
        self.dirty = true;
        !self.dozed && self.wake(now)
    }

    /// Touch-down or key-down: wake before any content changes, and out of doze. Returns true if
    /// the link must be turned on, which the input thread does at once.
    pub fn input(&mut self, now: u64) -> bool {
        self.dozed = false;
        self.wake(now)
    }

    /// The display is about to go off: finish what is in flight, drain, link off.
    pub fn doze(&mut self) {
        self.dozed = true;
        self.state = match self.state {
            State::Running | State::Draining | State::Dozing => State::Dozing,
            State::Stopped { .. } | State::DozeDrain | State::DozeOff => State::DozeOff,
            s @ State::LinkOff { .. } => s,
        };
    }

    fn wake(&mut self, now: u64) -> bool {
        let link_was_off = matches!(self.state, State::LinkOff { .. });
        self.state = match self.state {
            State::Stopped { at } | State::LinkOff { at } => {
                self.slept = now.saturating_sub(at);
                State::Running
            }
            // A doze cut short: in flight was finishing, so nothing was slept.
            _ => State::Running,
        };
        link_was_off
    }

    pub fn vblank(&mut self, now: u64) -> Action {
        match self.state {
            State::Running | State::Dozing => {
                self.dirty = false;
                Action::Tick {
                    quiet_bonus: u32::try_from(std::mem::take(&mut self.slept)).unwrap_or(u32::MAX),
                    freeze: self.state == State::Dozing,
                }
            }
            State::DozeDrain => {
                self.state = State::DozeOff;
                Action::Drain
            }
            State::DozeOff => {
                self.state = State::LinkOff { at: now };
                Action::LinkOff
            }
            State::Draining => {
                self.state = State::Stopped { at: now };
                Action::Drain
            }
            State::Stopped { at } if now.saturating_sub(at) >= self.hold_off => {
                self.state = State::LinkOff { at };
                Action::LinkOff
            }
            State::Stopped { .. } | State::LinkOff { .. } => Action::Sleep,
        }
    }

    /// After each tick: stop when the engine is idle and no damage arrived meanwhile.
    pub fn ticked(&mut self, stats: &Stats, allow_grey: bool) {
        if self.state == State::Running && !self.dirty && stats.idle(allow_grey) {
            self.state = State::Draining;
        } else if self.state == State::Dozing && stats.active == 0 {
            self.state = State::DozeDrain;
        }
    }
}

#[cfg(test)]
#[allow(
    clippy::panic,
    clippy::cast_possible_truncation,
    clippy::many_single_char_names,
    clippy::print_stderr,
    clippy::similar_names,
    reason = "tests"
)]
mod tests {
    use super::*;
    use crate::engine::{drive_len, level, target, CpuEngine, Params, CLASS_AUTO};
    use crate::waveform::EngineWaveform;

    /// Runs `frames` vblanks; `events(frame)` may damage the target. Returns the frames on which
    /// something was committed (ticks and drains) and the link-off frames.
    fn timeline(
        frames: u64,
        mut events: impl FnMut(u64, &mut Vec<u8>, &mut Scheduler),
    ) -> (Vec<u64>, Vec<u64>) {
        let wf = EngineWaveform::reference();
        let p = Params::new(&wf, 0);
        let mut e = CpuEngine::new(32, 4, 15, &p);
        let mut tg = vec![target(15, true, CLASS_AUTO); 32 * 4];
        let mut drive = vec![0; drive_len(32, 4)];
        let mut s = Scheduler::new(170);
        let (mut commits, mut offs) = (Vec::new(), Vec::new());
        for now in 0..frames {
            events(now, &mut tg, &mut s);
            match s.vblank(now) {
                Action::Tick {
                    quiet_bonus,
                    freeze,
                } => {
                    let q = Params {
                        quiet_bonus,
                        freeze,
                        ..p
                    };
                    let st = e.tick(&tg, &q, &wf.lut, &mut drive);
                    s.ticked(&st, p.allow_grey);
                    commits.push(now);
                }
                Action::Drain => commits.push(now),
                Action::LinkOff => offs.push(now),
                Action::Sleep => {}
            }
        }
        (commits, offs)
    }

    #[test]
    fn idle_panel_sends_nothing() {
        let (commits, offs) = timeline(1000, |_, _, _| {});
        assert!(commits.is_empty() && offs.is_empty());
    }

    #[test]
    fn stops_after_the_transition_and_wakes_on_damage() {
        let (commits, offs) = timeline(1000, |now, tg, s| {
            if now == 10 || now == 600 {
                tg[5] = target(if now == 10 { 0 } else { 15 }, now != 10, CLASS_AUTO);
                assert_eq!(s.damage(now), now == 10 || now == 600);
            }
        });
        // Damage at 10: ticks start on that vblank, 12 binary frames, one idle tick, one drain.
        assert_eq!(commits.first(), Some(&10));
        assert_eq!(commits.iter().filter(|&&f| f < 600).count(), 14);
        assert_eq!(offs, vec![23 + 170, 613 + 170]);
        // Nothing between the drain and the next damage.
        assert!(commits.iter().all(|&f| f <= 23 || f >= 600));
        assert_eq!(commits.iter().filter(|&&f| f >= 600).count(), 14);
    }

    #[test]
    fn input_wakes_the_link_before_content() {
        let mut s = Scheduler::new(170);
        assert!(s.input(5), "link was off: the input thread turns it on now");
        assert!(s.running());
        assert!(matches!(
            s.vblank(6),
            Action::Tick {
                quiet_bonus: 5,
                freeze: false
            }
        ));
        assert!(!s.damage(7), "already up");
    }

    #[test]
    fn doze_finishes_transitions_then_drains_then_turns_the_link_off() {
        let wf = EngineWaveform::reference();
        let p = Params::new(&wf, 0);
        let mut e = CpuEngine::new(32, 4, 15, &p);
        let mut tg = vec![target(15, true, CLASS_AUTO); 32 * 4];
        let mut drive = vec![0; drive_len(32, 4)];
        let mut s = Scheduler::new(170);
        let mut log = Vec::new();
        let mut asleep = (99, 99);
        for now in 0..400 {
            match now {
                10 => {
                    tg[5] = target(0, false, CLASS_AUTO);
                    s.damage(now);
                }
                14 => s.doze(),
                16 => {
                    tg[6] = target(0, false, CLASS_AUTO);
                    assert!(!s.damage(now), "content does not wake a dozing panel");
                }
                300 => {
                    asleep = (level(e.state[5]), level(e.state[6]));
                    assert!(s.input(now));
                }
                _ => {}
            }
            let a = s.vblank(now);
            if let Action::Tick {
                quiet_bonus,
                freeze,
            } = a
            {
                let q = Params {
                    quiet_bonus,
                    freeze,
                    ..p
                };
                let st = e.tick(&tg, &q, &wf.lut, &mut drive);
                s.ticked(&st, q.allow_grey);
            }
            if a != Action::Sleep {
                log.push((now, a));
            }
        }
        // Pixel 5 finishes its 12 frames (10-21) frozen from 14, one tick finds nothing in
        // flight, then the drain and the link off on consecutive vblanks. Pixel 6 waited.
        let at = |n: u64| log.iter().find(|(t, _)| *t == n).map(|(_, a)| *a);
        assert_eq!(
            at(21),
            Some(Action::Tick {
                quiet_bonus: 0,
                freeze: true
            })
        );
        assert_eq!(at(23), Some(Action::Drain));
        assert_eq!(at(24), Some(Action::LinkOff));
        assert!(log.iter().all(|(t, _)| *t <= 24 || *t >= 300));
        assert_eq!(asleep, (0, 15));
        // Input wakes it, and the waiting content follows.
        assert!(matches!(at(300), Some(Action::Tick { freeze: false, .. })));
        assert_eq!(level(e.state[6]), 0);
    }

    #[test]
    fn doze_when_idle_turns_the_link_off_at_once() {
        let mut s = Scheduler::new(170);
        s.input(0);
        s.vblank(1);
        s.ticked(&crate::engine::Stats::default(), true);
        assert_eq!(s.vblank(2), Action::Drain);
        s.doze();
        assert_eq!(s.vblank(3), Action::LinkOff);
        assert_eq!(s.vblank(4), Action::Sleep);
    }
}
