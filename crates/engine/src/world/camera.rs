//! Camera: follows a point, clamped to the room. Pure logic.

/// Top-left world pixel shown at the top-left of the screen, for one axis.
///
/// - Room bigger than the view: center on `focus`, but never show outside the room.
/// - Room smaller than the view: center the room (result is negative).
///
/// Rounded to whole pixels so tiles don't shimmer.
pub fn axis_origin(focus: f32, world: f32, view: f32) -> f32 {
    if world <= view {
        -((view - world) / 2.0).floor()
    } else {
        (focus - view / 2.0).clamp(0.0, world - view).round()
    }
}

/// [`axis_origin`] for both axes.
pub fn camera_origin(focus: (f32, f32), world: (f32, f32), view: (f32, f32)) -> (f32, f32) {
    (
        axis_origin(focus.0, world.0, view.0),
        axis_origin(focus.1, world.1, view.1),
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn follows_in_the_middle() {
        assert_eq!(axis_origin(500.0, 1000.0, 640.0), 180.0);
    }

    #[test]
    fn clamps_at_edges() {
        assert_eq!(axis_origin(10.0, 1000.0, 640.0), 0.0);
        assert_eq!(axis_origin(990.0, 1000.0, 640.0), 360.0);
    }

    #[test]
    fn centers_small_rooms() {
        // 384 px wide room in a 640 px view: 128 px border each side.
        assert_eq!(axis_origin(100.0, 384.0, 640.0), -128.0);
    }

    #[test]
    fn whole_pixels() {
        assert_eq!(axis_origin(500.4, 1000.0, 640.0).fract(), 0.0);
    }
}
