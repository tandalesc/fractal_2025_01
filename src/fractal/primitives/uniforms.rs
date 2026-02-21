use glam::Vec2;

/// GPU uniform buffer for the fractal shader.
///
/// With perturbation theory, the GPU only needs:
/// - center_px: widget center in physical pixels (where Δc = 0)
/// - scale: complex-plane distance per physical pixel (f32 is fine)
/// - max_iter / ref_iters: iteration bounds
/// - ref_center: the reference point C_ref (for fallback standard iteration)
///
/// The heavy-precision work (reference orbit) lives in a separate
/// storage buffer computed at f64 on the CPU.
#[derive(Copy, Clone, Debug, bytemuck::Pod, bytemuck::Zeroable)]
#[repr(C)]
pub struct Uniforms {
    pub center_px: Vec2,        //  8 bytes, offset  0 — widget center in physical pixels
    pub scale: f32,             //  4 bytes, offset  8 — complex-plane dist per physical pixel
    pub max_iter: u32,          //  4 bytes, offset 12
    pub ref_iters: u32,         //  4 bytes, offset 16
    pub ref_center_re: f32,     //  4 bytes, offset 20
    pub ref_center_im: f32,     //  4 bytes, offset 24
    pub _pad: u32,              //  4 bytes, offset 28
}                               // Total: 32 bytes (multiple of 16 ✓)
