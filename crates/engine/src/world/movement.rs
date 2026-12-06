//! Grid movement (DESIGN.md §4.2). Pure logic, no macroquad: unit-tested.
//!
//! - A character always rests on a tile and slides to the next one.
//! - A step, once started, always finishes.
//! - Pressing a direction turns the character immediately. It only starts
//!   walking if the key is held longer than `tap_threshold`, so a short tap
//!   just turns in place.
//! - When a step ends while a direction is still held, the next step starts
//!   at once (no tap delay), carrying over leftover time so speed stays even.

use data::Dir;

/// Step durations and the tap threshold, in seconds.
#[derive(Debug, Clone, Copy)]
pub struct StepTiming {
    pub walk: f32,
    pub run: f32,
    pub tap_threshold: f32,
}

/// What the player is pressing this frame.
#[derive(Debug, Clone, Copy, Default)]
pub struct DirInput {
    /// The direction to go, if any.
    pub dir: Option<Dir>,
    /// How long `dir` has been held.
    pub held_for: f32,
    pub run: bool,
}

#[derive(Debug, Clone, Copy)]
struct Step {
    from: (i32, i32),
    /// 0.0 at `from`, 1.0 at the destination tile.
    progress: f32,
    duration: f32,
}

#[derive(Debug, Clone)]
pub struct Mover {
    /// Current tile; during a step this is already the destination tile.
    pub tile: (i32, i32),
    pub facing: Dir,
    step: Option<Step>,
    /// Set on the frame a step finishes: leftover seconds to carry into the
    /// next step. Also lets a new direction skip the tap delay mid-walk.
    momentum: Option<f32>,
}

impl Mover {
    pub fn new(tile: (i32, i32), facing: Dir) -> Self {
        Self {
            tile,
            facing,
            step: None,
            momentum: None,
        }
    }

    pub fn is_moving(&self) -> bool {
        self.step.is_some()
    }

    /// Position in tiles, fractional while moving.
    pub fn position(&self) -> (f32, f32) {
        match self.step {
            None => (self.tile.0 as f32, self.tile.1 as f32),
            Some(s) => {
                let lerp = |a: i32, b: i32| a as f32 + (b - a) as f32 * s.progress;
                (lerp(s.from.0, self.tile.0), lerp(s.from.1, self.tile.1))
            }
        }
    }

    /// The tile the character is looking at.
    pub fn facing_tile(&self) -> (i32, i32) {
        let (dx, dy) = self.facing.delta();
        (self.tile.0 + dx, self.tile.1 + dy)
    }

    /// Places the character on a tile, cancelling any step.
    pub fn teleport(&mut self, tile: (i32, i32), facing: Dir) {
        *self = Mover::new(tile, facing);
    }

    /// Turns towards `dir` and starts a step if the next tile is free.
    /// Returns whether a step started.
    pub fn try_step(
        &mut self,
        dir: Dir,
        duration: f32,
        blocked: &dyn Fn(i32, i32) -> bool,
    ) -> bool {
        if self.is_moving() {
            return false;
        }
        self.facing = dir;
        let (dx, dy) = dir.delta();
        let to = (self.tile.0 + dx, self.tile.1 + dy);
        if blocked(to.0, to.1) {
            return false;
        }
        self.step = Some(Step {
            from: self.tile,
            progress: 0.0,
            duration: duration.max(0.001),
        });
        self.tile = to;
        true
    }

    /// The tile being left, while a step is in progress.
    pub fn step_from(&self) -> Option<(i32, i32)> {
        self.step.map(|s| s.from)
    }

    /// `(progress 0..1, duration)` of the step in progress.
    pub fn step_state(&self) -> Option<(f32, f32)> {
        self.step.map(|s| (s.progress, s.duration))
    }

    /// True while walking, including the in-between frame where one step has
    /// just ended and the next one starts right after.
    pub fn is_walking(&self) -> bool {
        self.step.is_some() || self.momentum.is_some()
    }

    /// Follower movement: walk to `target` (normally an adjacent tile),
    /// ignoring collision, starting at `progress` so it stays in sync with
    /// the character ahead. A step still in progress is finished first.
    pub fn follow_to(&mut self, target: (i32, i32), duration: f32, progress: f32) {
        self.step = None;
        if target == self.tile {
            return;
        }
        let delta = (target.0 - self.tile.0, target.1 - self.tile.1);
        match Dir::ALL.into_iter().find(|d| d.delta() == delta) {
            Some(dir) => {
                self.facing = dir;
                self.step = Some(Step {
                    from: self.tile,
                    progress: progress.clamp(0.0, 0.999),
                    duration: duration.max(0.001),
                });
                self.tile = target;
            }
            // Not adjacent (should not happen): jump there.
            None => self.tile = target,
        }
    }

    /// Advances the current step. Returns leftover seconds if it finished.
    pub fn advance(&mut self, dt: f32) -> Option<f32> {
        let step = self.step.as_mut()?;
        step.progress += dt / step.duration;
        if step.progress < 1.0 {
            return None;
        }
        let leftover = (step.progress - 1.0) * step.duration;
        self.step = None;
        Some(leftover)
    }
}

/// Runs one frame of player movement. Returns the tile the player arrived on
/// this frame, if a step finished (doors and triggers are checked there).
pub fn update_player(
    m: &mut Mover,
    input: DirInput,
    timing: &StepTiming,
    dt: f32,
    blocked: &dyn Fn(i32, i32) -> bool,
) -> Option<(i32, i32)> {
    if m.is_moving() {
        let leftover = m.advance(dt)?;
        m.momentum = Some(leftover);
        return Some(m.tile);
    }

    let carry = m.momentum.take();
    let dir = input.dir?;

    // Standing still and the key was only just pressed: turn, don't walk yet.
    if carry.is_none() && input.held_for < timing.tap_threshold {
        m.facing = dir;
        return None;
    }

    let duration = if input.run { timing.run } else { timing.walk };
    if m.try_step(dir, duration, blocked) {
        if let Some(leftover) = m.advance(dt + carry.unwrap_or(0.0)) {
            // Only on huge frame times; treat it as a normal arrival.
            m.momentum = Some(leftover);
            return Some(m.tile);
        }
    }
    None
}

#[cfg(test)]
mod tests {
    use super::*;

    const T: StepTiming = StepTiming {
        walk: 0.2,
        run: 0.1,
        tap_threshold: 0.08,
    };
    const DT: f32 = 0.01;

    fn open(_: i32, _: i32) -> bool {
        false
    }

    fn hold(dir: Dir, held_for: f32) -> DirInput {
        DirInput {
            dir: Some(dir),
            held_for,
            run: false,
        }
    }

    /// Simulates holding `dir` for `secs`, starting from a fresh press.
    /// Returns every tile arrived on.
    fn hold_for(
        m: &mut Mover,
        dir: Dir,
        secs: f32,
        blocked: &dyn Fn(i32, i32) -> bool,
    ) -> Vec<(i32, i32)> {
        let mut arrived = Vec::new();
        let mut held = 0.0;
        while held < secs {
            if let Some(t) = update_player(m, hold(dir, held), &T, DT, blocked) {
                arrived.push(t);
            }
            held += DT;
        }
        arrived
    }

    #[test]
    fn short_tap_only_turns() {
        let mut m = Mover::new((5, 5), Dir::Down);
        hold_for(&mut m, Dir::Left, 0.05, &open);
        // Key released.
        for _ in 0..50 {
            update_player(&mut m, DirInput::default(), &T, DT, &open);
        }
        assert_eq!(m.tile, (5, 5));
        assert_eq!(m.facing, Dir::Left);
        assert!(!m.is_moving());
    }

    #[test]
    fn holding_walks_continuously() {
        let mut m = Mover::new((0, 0), Dir::Down);
        // 0.08 s tap delay + 3 steps of 0.2 s, plus a little slack.
        let arrived = hold_for(&mut m, Dir::Right, 0.08 + 0.6 + 0.015, &open);
        assert_eq!(arrived, vec![(1, 0), (2, 0), (3, 0)]);
        assert_eq!(m.facing, Dir::Right);
    }

    #[test]
    fn a_started_step_always_finishes() {
        let mut m = Mover::new((0, 0), Dir::Down);
        hold_for(&mut m, Dir::Down, 0.1, &open);
        assert!(m.is_moving());
        let mut arrived = None;
        for _ in 0..30 {
            arrived = arrived.or(update_player(&mut m, DirInput::default(), &T, DT, &open));
        }
        assert_eq!(arrived, Some((0, 1)));
        assert_eq!(m.position(), (0.0, 1.0));
    }

    #[test]
    fn walls_block_but_still_turn() {
        let wall = |x: i32, _y: i32| x == 1;
        let mut m = Mover::new((0, 0), Dir::Down);
        let arrived = hold_for(&mut m, Dir::Right, 0.5, &wall);
        assert!(arrived.is_empty());
        assert_eq!(m.tile, (0, 0));
        assert_eq!(m.facing, Dir::Right);
    }

    #[test]
    fn running_is_faster() {
        let mut m = Mover::new((0, 0), Dir::Down);
        let mut held = 0.0;
        let mut steps = 0;
        while held < 0.08 + 0.4 {
            let input = DirInput {
                dir: Some(Dir::Down),
                held_for: held,
                run: true,
            };
            steps += update_player(&mut m, input, &T, DT, &open).is_some() as u32;
            held += DT;
        }
        assert!(steps >= 3, "ran only {steps} tiles");
    }

    #[test]
    fn changing_direction_mid_walk_has_no_tap_delay() {
        let mut m = Mover::new((0, 0), Dir::Down);
        // Hold right until the first step lands.
        let mut held = 0.0;
        while update_player(&mut m, hold(Dir::Right, held), &T, DT, &open).is_none() {
            held += DT;
            assert!(held < 1.0, "never arrived");
        }
        assert_eq!(m.tile, (1, 0));
        // Down pressed fresh on the very next frame: steps at once, no tap delay.
        update_player(&mut m, hold(Dir::Down, 0.0), &T, DT, &open);
        assert_eq!(m.facing, Dir::Down);
        assert!(m.is_moving());
        assert_eq!(m.tile, (1, 1));
    }

    #[test]
    fn position_interpolates() {
        let mut m = Mover::new((0, 0), Dir::Down);
        assert!(m.try_step(Dir::Right, 0.2, &open));
        m.advance(0.1);
        let (x, y) = m.position();
        assert!((x - 0.5).abs() < 1e-5 && y == 0.0);
    }
}
