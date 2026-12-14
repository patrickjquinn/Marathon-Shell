//! When to clear ghosts. Fast binary drive leaves remnants that build up, so, following E Ink's
//! A2 guidance and what readers do:
//!
//! - **White wrap**: a run of fast drive (scrolling, a fling, video) starts and ends on white.
//! - **Tile budget**: each 16×16 tile counts its changes; when the panel goes idle, tiles over
//!   the budget are cleared and every count starts again.
//! - **Every Nth replace**: every `clear_every`-th full-screen change clears the whole panel
//!   (`KOReader`'s "full refresh rate").
//!
//! A clear is a pass through white that the drive loop applies by overriding the target.

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct GhostConfig {
    pub white_wrap: bool,
    /// Changes a tile may take between idles before it is cleared; 0 turns the budget off.
    pub tile_budget: u16,
    /// Full-screen changes per full clear; 0 turns it off.
    pub clear_every: u32,
}

impl Default for GhostConfig {
    /// Starting points until a camera on the panel tunes them.
    fn default() -> Self {
        Self {
            white_wrap: true,
            tile_budget: 64,
            clear_every: 6,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Clear {
    Full,
    /// Tile indices, row-major in 16×16 tiles.
    Tiles(Vec<usize>),
}

#[derive(Debug)]
pub struct Ghost {
    pub cfg: GhostConfig,
    changes: Vec<u16>,
    replaced: u32,
}

impl Ghost {
    pub fn new(cfg: GhostConfig, tiles: usize) -> Self {
        Self {
            cfg,
            changes: vec![0; tiles],
            replaced: 0,
        }
    }

    /// A run of fast drive starts or ends.
    pub fn fast_run(&self) -> Option<Clear> {
        self.cfg.white_wrap.then_some(Clear::Full)
    }

    /// These tiles' targets changed.
    pub fn changed(&mut self, tiles: impl IntoIterator<Item = usize>) {
        for t in tiles {
            self.changes[t] = self.changes[t].saturating_add(1);
        }
    }

    /// Most of the screen changed at once.
    pub fn replaced(&mut self) -> Option<Clear> {
        if self.cfg.clear_every == 0 {
            return None;
        }
        self.replaced += 1;
        if self.replaced < self.cfg.clear_every {
            return None;
        }
        self.replaced = 0;
        self.changes.fill(0);
        Some(Clear::Full)
    }

    /// The panel went idle: tiles over budget are cleared, and every budget starts again.
    pub fn idle(&mut self) -> Option<Clear> {
        let budget = self.cfg.tile_budget;
        let over: Vec<usize> = (0..self.changes.len())
            .filter(|&t| budget != 0 && self.changes[t] > budget)
            .collect();
        self.changes.fill(0);
        (!over.is_empty()).then_some(Clear::Tiles(over))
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

    #[test]
    fn fast_runs_are_wrapped_in_white() {
        let mut g = Ghost::new(GhostConfig::default(), 4);
        assert_eq!(g.fast_run(), Some(Clear::Full));
        g.cfg.white_wrap = false;
        assert_eq!(g.fast_run(), None);
    }

    #[test]
    fn tiles_over_budget_clear_when_idle_and_the_budget_resets() {
        let cfg = GhostConfig {
            tile_budget: 3,
            ..GhostConfig::default()
        };
        let mut g = Ghost::new(cfg, 4);
        for _ in 0..4 {
            g.changed([1, 2]);
        }
        g.changed([2]);
        g.changed([3]);
        assert_eq!(g.idle(), Some(Clear::Tiles(vec![1, 2])));
        assert_eq!(g.idle(), None);
        g.cfg.tile_budget = 0;
        for _ in 0..100 {
            g.changed([0]);
        }
        assert_eq!(g.idle(), None);
    }

    #[test]
    fn every_nth_replace_clears_everything() {
        let mut g = Ghost::new(GhostConfig::default(), 4);
        let clears: Vec<bool> = (0..13).map(|_| g.replaced().is_some()).collect();
        let at: Vec<usize> = (0..13).filter(|&i| clears[i]).collect();
        assert_eq!(at, vec![5, 11]);
        g.cfg.clear_every = 0;
        assert!((0..20).all(|_| g.replaced().is_none()));
    }
}
