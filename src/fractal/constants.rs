use glam::DVec2;

pub const ZOOM_MIN: f32 = 1.0;
pub const ZOOM_DEFAULT: f32 = 2.0;
pub const ZOOM_MAX: f32 = 45.0; // limited by f64 reference orbit precision (~52 bits)

pub const ZOOM_PIXELS_FACTOR: f32 = 200.0;
pub const ZOOM_WHEEL_SCALE: f32 = 0.2;

/// Iteration limits. ITERS_MAX also determines the orbit buffer size on the GPU
/// (ITERS_MAX × 8 bytes = 240KB at 30000).
pub const ITERS_MIN: u32 = 200;
pub const ITERS_MAX: u32 = 30000;

/// Quality multiplier for auto-scaled iterations.
/// At 1.0×, iterations scale automatically with zoom depth.
/// Lower = faster but blockier at deep zoom. Higher = sharper but slower.
pub const ITER_SCALE_MIN: f32 = 0.25;
pub const ITER_SCALE_DEFAULT: f32 = 1.0;
pub const ITER_SCALE_MAX: f32 = 4.0;

pub const CENTER_DEFAULT: DVec2 = DVec2::new(-1.5, 0.0);
