//! Input abstraction.
//!
//! Game code never asks "is Z down?". It asks "is `Action::Confirm` pressed?".
//! `KeyBindings` maps keys to actions; `InputState` tracks per-action
//! pressed / held / released state and how long an action has been held.
//! The hold time is what M1 needs for "short tap only turns, holding walks".

use macroquad::input::{is_key_down, KeyCode};

/// Every logical input the engine understands.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Action {
    Up,
    Down,
    Left,
    Right,
    /// Z / Enter: interact, advance dialogue, select.
    Confirm,
    /// X / Backspace: cancel, back.
    Cancel,
    /// C / Escape: open the menu.
    Menu,
    /// Shift: run.
    Run,
    /// F1: debug overlay.
    DebugOverlay,
    /// F5: hot reload.
    Reload,
    /// F2 (debug, until the menu exists): next party member becomes leader.
    CycleLeader,
    /// A / S: control the previous / next member in battle.
    PrevMember,
    NextMember,
    /// ` or F12: debug console.
    Console,
}

impl Action {
    /// All actions, in index order. Used to iterate and to size arrays.
    pub const ALL: [Action; 14] = [
        Action::Up,
        Action::Down,
        Action::Left,
        Action::Right,
        Action::Confirm,
        Action::Cancel,
        Action::Menu,
        Action::Run,
        Action::DebugOverlay,
        Action::Reload,
        Action::CycleLeader,
        Action::PrevMember,
        Action::NextMember,
        Action::Console,
    ];
    pub const COUNT: usize = Self::ALL.len();

    /// Position of this action in `ALL`. Field-less enums convert to their
    /// declaration index with `as`.
    fn index(self) -> usize {
        self as usize
    }
}

/// Which keys trigger which action. Several keys may map to one action.
#[derive(Debug, Clone)]
pub struct KeyBindings {
    keys: [Vec<KeyCode>; Action::COUNT],
}

impl Default for KeyBindings {
    fn default() -> Self {
        // `std::array::from_fn` builds a fixed-size array by calling the
        // closure once per index, so we don't have to write 10 entries by hand.
        let keys = std::array::from_fn(|i| {
            use KeyCode::*;
            match Action::ALL[i] {
                Action::Up => vec![Up],
                Action::Down => vec![Down],
                Action::Left => vec![Left],
                Action::Right => vec![Right],
                Action::Confirm => vec![Z, Enter],
                Action::Cancel => vec![X, Backspace],
                Action::Menu => vec![C, Escape],
                Action::Run => vec![LeftShift, RightShift],
                Action::DebugOverlay => vec![F1],
                Action::Reload => vec![F5],
                Action::CycleLeader => vec![F2],
                Action::PrevMember => vec![A],
                Action::NextMember => vec![S],
                Action::Console => vec![GraveAccent, F12],
            }
        });
        Self { keys }
    }
}

impl KeyBindings {
    pub fn keys(&self, action: Action) -> &[KeyCode] {
        &self.keys[action.index()]
    }

    pub fn set(&mut self, action: Action, keys: Vec<KeyCode>) {
        self.keys[action.index()] = keys;
    }

    /// Reads the real keyboard through macroquad.
    pub fn is_down(&self, action: Action) -> bool {
        self.keys(action).iter().any(|&k| is_key_down(k))
    }
}

#[derive(Debug, Clone, Copy, Default)]
struct ActionState {
    held: bool,
    pressed: bool,
    released: bool,
    /// Seconds since the last press. Kept on the release frame so a caller
    /// can tell a short tap from a long hold.
    held_for: f32,
}

/// Per-frame action state. Pure logic: feed it "is this action down?" and
/// the frame time; it does not touch macroquad, so it is unit-testable.
#[derive(Debug, Clone, Default)]
pub struct InputState {
    states: [ActionState; Action::COUNT],
}

impl InputState {
    /// Advances one frame. `is_down` reports the raw state of each action.
    ///
    /// `impl FnMut(Action) -> bool` accepts any closure; tests pass a fake
    /// keyboard, the engine passes `|a| bindings.is_down(a)`.
    pub fn update(&mut self, dt: f32, mut is_down: impl FnMut(Action) -> bool) {
        for action in Action::ALL {
            let s = &mut self.states[action.index()];
            let down = is_down(action);
            s.pressed = down && !s.held;
            s.released = !down && s.held;
            if s.pressed {
                s.held_for = 0.0;
            } else if down {
                s.held_for += dt;
            }
            s.held = down;
        }
    }

    /// True only on the frame the action went down.
    pub fn pressed(&self, action: Action) -> bool {
        self.states[action.index()].pressed
    }

    /// True while the action is down (including the press frame).
    pub fn held(&self, action: Action) -> bool {
        self.states[action.index()].held
    }

    /// True only on the frame the action went up.
    pub fn released(&self, action: Action) -> bool {
        self.states[action.index()].released
    }

    /// Seconds the action has been held. On the release frame this is the
    /// total length of the press.
    pub fn held_for(&self, action: Action) -> f32 {
        self.states[action.index()].held_for
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const DT: f32 = 0.016;

    /// Steps the state with only `down` held (or nothing if `None`).
    fn step(state: &mut InputState, down: Option<Action>) {
        state.update(DT, |a| Some(a) == down);
    }

    #[test]
    fn action_indices_match_all_order() {
        for (i, a) in Action::ALL.iter().enumerate() {
            assert_eq!(a.index(), i);
        }
    }

    #[test]
    fn press_hold_release_cycle() {
        let mut s = InputState::default();

        step(&mut s, Some(Action::Confirm));
        assert!(s.pressed(Action::Confirm));
        assert!(s.held(Action::Confirm));
        assert_eq!(s.held_for(Action::Confirm), 0.0);

        step(&mut s, Some(Action::Confirm));
        assert!(!s.pressed(Action::Confirm));
        assert!(s.held(Action::Confirm));
        assert!((s.held_for(Action::Confirm) - DT).abs() < 1e-6);

        step(&mut s, None);
        assert!(s.released(Action::Confirm));
        assert!(!s.held(Action::Confirm));
        // Duration survives the release frame.
        assert!((s.held_for(Action::Confirm) - DT).abs() < 1e-6);

        step(&mut s, None);
        assert!(!s.released(Action::Confirm));
    }

    #[test]
    fn actions_are_independent() {
        let mut s = InputState::default();
        step(&mut s, Some(Action::Up));
        assert!(s.pressed(Action::Up));
        assert!(!s.pressed(Action::Down));
        assert!(!s.held(Action::Confirm));
    }

    #[test]
    fn repress_resets_hold_time() {
        let mut s = InputState::default();
        for _ in 0..10 {
            step(&mut s, Some(Action::Left));
        }
        step(&mut s, None);
        step(&mut s, Some(Action::Left));
        assert!(s.pressed(Action::Left));
        assert_eq!(s.held_for(Action::Left), 0.0);
    }

    #[test]
    fn default_bindings_cover_every_action() {
        let b = KeyBindings::default();
        for a in Action::ALL {
            assert!(!b.keys(a).is_empty(), "{a:?} has no key");
        }
    }
}
