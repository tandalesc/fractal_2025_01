use glam::{DVec2, Vec2};
use iced::Rectangle;

use crate::fractal::constants::*;

#[derive(Debug, Clone, Copy)]
pub struct Controls {
    pub iter_scale: f32,  // quality multiplier for auto-scaled iterations
    pub zoom: f32,        // f32 is fine for the UI slider
    pub center: DVec2,    // f64 — this is where precision matters
}

impl Controls {
    /// Scale factor converting pixel distance to complex-plane distance.
    /// Computed in f64 so we don't lose precision at deep zoom.
    pub fn scale(&self) -> f64 {
        1.0 / 2.0_f64.powf(self.zoom as f64) / ZOOM_PIXELS_FACTOR as f64
    }

    /// Auto-scaled iteration count based on zoom depth.
    ///
    /// Deeper zooms reveal finer Mandelbrot structure that needs more
    /// iterations to resolve. The formula `200 × (zoom/2)^1.5` gives:
    ///   zoom  2 →   200 iters
    ///   zoom 10 →  2236 iters
    ///   zoom 20 →  6325 iters
    ///   zoom 30 → 10000 iters (capped)
    ///
    /// The `iter_scale` multiplier lets the user trade quality vs speed.
    pub fn max_iter(&self) -> u32 {
        let base = 200.0 * (self.zoom as f64 / 2.0).max(1.0).powf(1.5);
        let scaled = base * self.iter_scale as f64;
        (scaled as u32).clamp(ITERS_MIN, ITERS_MAX)
    }
}

impl Default for Controls {
    fn default() -> Self {
        Self {
            iter_scale: ITER_SCALE_DEFAULT,
            zoom: ZOOM_DEFAULT,
            center: CENTER_DEFAULT,
        }
    }
}

#[derive(Debug, Clone)]
pub enum Message {
    UpdateIterScale(f32),
    UpdateZoom(f32),
    PanningDelta(Vec2),
    ZoomDelta(Vec2, Rectangle, f32),
}

pub enum MouseInteraction {
    Idle,
    Panning(Vec2),
}

impl Default for MouseInteraction {
    fn default() -> Self {
        MouseInteraction::Idle
    }
}
