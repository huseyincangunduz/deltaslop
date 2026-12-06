//! Virtual 640×480 screen with integer scaling.
//!
//! Everything is drawn into a fixed-size render target, which is then copied
//! to the window at the largest whole-number scale that fits, centered, with
//! black bars around it. Whole-number scaling keeps pixel art crisp.

use macroquad::prelude::*;

pub const VIRTUAL_WIDTH: u32 = 640;
pub const VIRTUAL_HEIGHT: u32 = 480;

/// Where the virtual screen lands inside the window, in window pixels.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Viewport {
    pub x: f32,
    pub y: f32,
    pub width: f32,
    pub height: f32,
    pub scale: u32,
}

/// Largest integer scale that fits in the window (at least 1), centered.
///
/// If the window is smaller than 640×480, scale stays 1 and the picture is
/// cropped rather than blurred.
pub fn integer_viewport(window_w: f32, window_h: f32) -> Viewport {
    let sx = (window_w / VIRTUAL_WIDTH as f32).floor();
    let sy = (window_h / VIRTUAL_HEIGHT as f32).floor();
    let scale = sx.min(sy).max(1.0) as u32;
    let width = (VIRTUAL_WIDTH * scale) as f32;
    let height = (VIRTUAL_HEIGHT * scale) as f32;
    Viewport {
        // Round so the image starts on a whole pixel; half-pixel offsets blur.
        x: ((window_w - width) / 2.0).round(),
        y: ((window_h - height) / 2.0).round(),
        width,
        height,
        scale,
    }
}

pub struct VirtualScreen {
    target: RenderTarget,
    camera: Camera2D,
}

impl VirtualScreen {
    pub fn new() -> Self {
        let target = render_target(VIRTUAL_WIDTH, VIRTUAL_HEIGHT);
        target.texture.set_filter(FilterMode::Nearest);
        let mut camera = Camera2D::from_display_rect(Rect::new(
            0.0,
            0.0,
            VIRTUAL_WIDTH as f32,
            VIRTUAL_HEIGHT as f32,
        ));
        camera.render_target = Some(target.clone());
        Self { target, camera }
    }

    /// Start drawing into the virtual screen. Coordinates are 0..640 × 0..480,
    /// y pointing down.
    pub fn begin(&self) {
        set_camera(&self.camera);
    }

    /// Copy the virtual screen to the window.
    pub fn present(&self) {
        set_default_camera();
        clear_background(BLACK);
        let vp = integer_viewport(screen_width(), screen_height());
        draw_texture_ex(
            &self.target.texture,
            vp.x,
            vp.y,
            WHITE,
            DrawTextureParams {
                dest_size: Some(vec2(vp.width, vp.height)),
                // Render targets come out upside down in macroquad.
                flip_y: true,
                ..Default::default()
            },
        );
    }
}

impl Default for VirtualScreen {
    fn default() -> Self {
        Self::new()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn exact_fit_scale_one() {
        let vp = integer_viewport(640.0, 480.0);
        assert_eq!(vp.scale, 1);
        assert_eq!((vp.x, vp.y, vp.width, vp.height), (0.0, 0.0, 640.0, 480.0));
    }

    #[test]
    fn picks_largest_whole_scale_and_centers() {
        // 1920×1080: width allows 3, height allows 2 → 2.
        let vp = integer_viewport(1920.0, 1080.0);
        assert_eq!(vp.scale, 2);
        assert_eq!((vp.width, vp.height), (1280.0, 960.0));
        assert_eq!((vp.x, vp.y), (320.0, 60.0));
    }

    #[test]
    fn small_window_keeps_scale_one() {
        let vp = integer_viewport(300.0, 200.0);
        assert_eq!(vp.scale, 1);
        assert_eq!((vp.width, vp.height), (640.0, 480.0));
    }

    #[test]
    fn odd_margins_are_whole_pixels() {
        let vp = integer_viewport(641.0, 481.0);
        assert_eq!(vp.x.fract(), 0.0);
        assert_eq!(vp.y.fract(), 0.0);
    }
}
