//! Party on the map: the leader is player-controlled, the others follow
//! (DESIGN.md §3, §4.2). Pure logic, no macroquad: unit-tested.
//!
//! Following works with a step queue: when the leader starts a step, every
//! follower walks to the tile the member in front of it just left, with the
//! same duration and progress, so the line moves as one "snake".
//! Followers ignore collision and the leader can walk through them.

use data::Dir;

use super::movement::{update_player, DirInput, Mover, StepTiming};

/// Positions of the party, slot 0 = leader. Which character stands in which
/// slot is decided elsewhere, so changing the leader does not move anyone.
#[derive(Debug, Clone)]
pub struct PartyMovers {
    pub slots: Vec<Mover>,
}

impl PartyMovers {
    /// Everyone starts on the same tile, as after a teleport.
    pub fn new(size: usize, tile: (i32, i32), facing: Dir) -> Self {
        Self {
            slots: vec![Mover::new(tile, facing); size.max(1)],
        }
    }

    pub fn leader(&self) -> &Mover {
        &self.slots[0]
    }

    pub fn teleport(&mut self, tile: (i32, i32), facing: Dir) {
        for m in &mut self.slots {
            m.teleport(tile, facing);
        }
    }

    /// Adds or removes slots so there are `n` (at least 1). New slots
    /// appear on the last member's tile.
    pub fn resize(&mut self, n: usize) {
        let n = n.max(1);
        let last = self.slots[self.slots.len() - 1].clone();
        self.slots.truncate(n);
        while self.slots.len() < n {
            self.slots.push(Mover::new(last.tile, last.facing));
        }
    }

    /// A scripted step of the leader, ignoring collision. Followers trail
    /// as usual.
    pub fn script_step(&mut self, dir: Dir, duration: f32) {
        let before: Vec<(i32, i32)> = self.slots.iter().map(|m| m.tile).collect();
        let (dx, dy) = dir.delta();
        self.slots[0].follow_to((before[0].0 + dx, before[0].1 + dy), duration, 0.0);
        for i in 1..self.slots.len() {
            self.slots[i].follow_to(before[i - 1], duration, 0.0);
        }
    }

    /// One frame. Returns the tile the leader arrived on, if any.
    pub fn update(
        &mut self,
        input: DirInput,
        timing: &StepTiming,
        dt: f32,
        blocked: &dyn Fn(i32, i32) -> bool,
    ) -> Option<(i32, i32)> {
        for follower in &mut self.slots[1..] {
            follower.advance(dt);
        }

        let before: Vec<(i32, i32)> = self.slots.iter().map(|m| m.tile).collect();
        let arrived = update_player(&mut self.slots[0], input, timing, dt, blocked);

        // The leader started a new step this frame: everyone moves up one place.
        if self.slots[0].tile != before[0] {
            if let Some((progress, duration)) = self.slots[0].step_state() {
                for i in 1..self.slots.len() {
                    self.slots[i].follow_to(before[i - 1], duration, progress);
                }
            }
        }
        arrived
    }
}

/// How long a character may stand still before the idle animation shows.
/// Bridges the single frame between two steps so walking doesn't flicker.
const IDLE_GRACE: f32 = 0.05;

/// Animation timing for one character.
#[derive(Debug, Clone, Default)]
pub struct AnimClock {
    /// Seconds into the current animation.
    pub time: f32,
    idle_for: f32,
    walking: bool,
}

impl AnimClock {
    /// `speed` scales playback (2.0 while running).
    pub fn update(&mut self, dt: f32, moving: bool, speed: f32) {
        if moving {
            if !self.walking {
                // Start the walk cycle from its first frame.
                self.time = 0.0;
            }
            self.idle_for = 0.0;
            self.walking = true;
            self.time += dt * speed;
        } else {
            self.idle_for += dt;
            if self.walking && self.idle_for >= IDLE_GRACE {
                self.walking = false;
                self.time = 0.0;
            }
            if !self.walking {
                self.time += dt;
            }
        }
    }

    pub fn walking(&self) -> bool {
        self.walking
    }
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

    /// Holds `dir` until the leader has arrived on `steps` new tiles.
    fn walk(p: &mut PartyMovers, dir: Dir, steps: usize, blocked: &dyn Fn(i32, i32) -> bool) {
        let mut held = 0.0;
        let mut arrived = 0;
        while arrived < steps {
            let input = DirInput {
                dir: Some(dir),
                held_for: held,
                run: false,
            };
            arrived += p.update(input, &T, DT, blocked).is_some() as usize;
            held += DT;
            assert!(held < 10.0, "leader got stuck");
        }
        // Release and let everyone settle.
        for _ in 0..50 {
            p.update(DirInput::default(), &T, DT, blocked);
        }
    }

    fn tiles(p: &PartyMovers) -> Vec<(i32, i32)> {
        p.slots.iter().map(|m| m.tile).collect()
    }

    #[test]
    fn followers_unstack_and_trail_the_leader() {
        let mut p = PartyMovers::new(3, (0, 0), Dir::Down);
        walk(&mut p, Dir::Right, 1, &open);
        assert_eq!(tiles(&p), vec![(1, 0), (0, 0), (0, 0)]);
        walk(&mut p, Dir::Right, 2, &open);
        assert_eq!(tiles(&p), vec![(3, 0), (2, 0), (1, 0)]);
    }

    #[test]
    fn followers_take_the_same_path_around_corners() {
        let mut p = PartyMovers::new(3, (0, 0), Dir::Down);
        walk(&mut p, Dir::Right, 3, &open);
        walk(&mut p, Dir::Down, 2, &open);
        assert_eq!(tiles(&p), vec![(3, 2), (3, 1), (3, 0)]);
        assert_eq!(p.slots[1].facing, Dir::Down);
        assert_eq!(
            p.slots[2].facing,
            Dir::Right,
            "still facing the way it last walked"
        );
    }

    #[test]
    fn followers_wait_when_leader_is_blocked() {
        let wall = |x: i32, _: i32| x == 2;
        let mut p = PartyMovers::new(3, (0, 0), Dir::Down);
        walk(&mut p, Dir::Right, 1, &wall);
        let before = tiles(&p);
        // Push against the wall for a while.
        let mut held = 0.0;
        for _ in 0..50 {
            let input = DirInput {
                dir: Some(Dir::Right),
                held_for: held,
                run: false,
            };
            p.update(input, &T, DT, &wall);
            held += DT;
        }
        assert_eq!(tiles(&p), before);
    }

    #[test]
    fn followers_move_in_sync_with_the_leader() {
        let mut p = PartyMovers::new(2, (0, 0), Dir::Down);
        walk(&mut p, Dir::Right, 1, &open);
        // Start a second step and stop mid-way.
        let mut held = 0.0;
        while !p.leader().is_moving() || p.leader().step_state().unwrap().0 < 0.5 {
            let input = DirInput {
                dir: Some(Dir::Right),
                held_for: held,
                run: false,
            };
            p.update(input, &T, DT, &open);
            held += DT;
        }
        let (lx, _) = p.slots[0].position();
        let (fx, _) = p.slots[1].position();
        assert!((lx - fx - 1.0).abs() < 1e-4, "leader {lx}, follower {fx}");
    }

    #[test]
    fn script_step_ignores_walls_and_followers_trail() {
        let wall = |_: i32, _: i32| true;
        let mut p = PartyMovers::new(2, (0, 0), Dir::Down);
        p.script_step(Dir::Right, 0.2);
        for _ in 0..30 {
            p.update(DirInput::default(), &T, DT, &wall);
        }
        p.script_step(Dir::Right, 0.2);
        for _ in 0..30 {
            p.update(DirInput::default(), &T, DT, &wall);
        }
        assert_eq!(tiles(&p), vec![(2, 0), (1, 0)]);
    }

    #[test]
    fn resize_adds_on_last_tile() {
        let mut p = PartyMovers::new(1, (3, 3), Dir::Left);
        p.resize(3);
        assert_eq!(tiles(&p), vec![(3, 3); 3]);
        p.resize(0);
        assert_eq!(p.slots.len(), 1);
    }

    #[test]
    fn teleport_stacks_everyone() {
        let mut p = PartyMovers::new(3, (0, 0), Dir::Down);
        walk(&mut p, Dir::Right, 2, &open);
        p.teleport((5, 5), Dir::Up);
        assert_eq!(tiles(&p), vec![(5, 5); 3]);
        assert!(p
            .slots
            .iter()
            .all(|m| m.facing == Dir::Up && !m.is_moving()));
    }

    #[test]
    fn anim_clock_bridges_gaps_and_resets() {
        let mut c = AnimClock::default();
        c.update(0.1, true, 1.0);
        assert!(c.walking());
        // One still frame between steps: keep walking, keep time.
        c.update(0.016, false, 1.0);
        assert!(c.walking());
        c.update(0.1, true, 1.0);
        assert!((c.time - 0.2).abs() < 1e-5);
        // Long stop: idle, restart from frame 0 on the next walk.
        c.update(0.2, false, 1.0);
        assert!(!c.walking());
        c.update(0.05, true, 2.0);
        assert!((c.time - 0.1).abs() < 1e-5);
    }
}
