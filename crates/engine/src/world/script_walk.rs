//! Paths for `move <who> to <x> <y>` and `move <who> <dir> <n>`.
//!
//! Scripted walks ignore collision: the author places the actors, and a
//! cutscene must never get stuck on a wall. Pure logic, unit-tested.

use std::collections::VecDeque;

use data::Dir;
use story::ast::MoveTarget;

/// Steps from `from` to the target: horizontal first, then vertical.
pub fn steps(from: (i32, i32), target: &MoveTarget) -> VecDeque<Dir> {
    match *target {
        MoveTarget::Steps(dir, n) => std::iter::repeat_n(dir, n as usize).collect(),
        MoveTarget::Tile(x, y) => {
            let (dx, dy) = (x - from.0, y - from.1);
            let h = if dx > 0 { Dir::Right } else { Dir::Left };
            let v = if dy > 0 { Dir::Down } else { Dir::Up };
            std::iter::repeat_n(h, dx.unsigned_abs() as usize)
                .chain(std::iter::repeat_n(v, dy.unsigned_abs() as usize))
                .collect()
        }
    }
}

/// The direction that looks back at someone facing `dir`.
pub fn opposite(dir: Dir) -> Dir {
    match dir {
        Dir::Up => Dir::Down,
        Dir::Down => Dir::Up,
        Dir::Left => Dir::Right,
        Dir::Right => Dir::Left,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn steps_in_a_direction() {
        let s: Vec<Dir> = steps((0, 0), &MoveTarget::Steps(Dir::Up, 3)).into();
        assert_eq!(s, [Dir::Up; 3]);
    }

    #[test]
    fn horizontal_then_vertical() {
        let s: Vec<Dir> = steps((5, 5), &MoveTarget::Tile(3, 7)).into();
        assert_eq!(s, [Dir::Left, Dir::Left, Dir::Down, Dir::Down]);
        assert!(steps((1, 1), &MoveTarget::Tile(1, 1)).is_empty());
    }
}
