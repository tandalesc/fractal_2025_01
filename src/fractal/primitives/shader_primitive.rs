use glam::{DVec2, Vec2};
use iced::Rectangle;
use iced::widget::shader::{self, Viewport};

use super::controls::Controls;
use super::pipeline::FragmentShaderPipeline;
use super::uniforms::Uniforms;

#[derive(Debug)]
pub struct FragmentShaderPrimitive {
    controls: Controls,
}

impl FragmentShaderPrimitive {
    pub fn new(controls: Controls) -> Self {
        Self { controls }
    }
}

/// Count escape iterations for a candidate reference point (no orbit storage).
///
/// This is a lightweight probe — same math as compute_reference_orbit but
/// without allocating or storing the orbit. Used to quickly evaluate many
/// candidate points when searching for a good reference.
fn probe_escape_count(point: DVec2, max_iter: u32) -> u32 {
    let c_re = point.x;
    let c_im = point.y;
    let mut z_re = 0.0_f64;
    let mut z_im = 0.0_f64;

    for i in 0..max_iter {
        if z_re * z_re + z_im * z_im > 65536.0 {
            return i;
        }
        let new_re = z_re * z_re - z_im * z_im + c_re;
        let new_im = 2.0 * z_re * z_im + c_im;
        z_re = new_re;
        z_im = new_im;
    }
    max_iter
}

/// Select the best reference point for perturbation theory.
///
/// A good reference point is one whose orbit stays bounded for as many
/// iterations as possible (ideally inside the Mandelbrot set = max_iter).
/// The longer the reference orbit, the more pixels can use fast perturbation
/// (Phase 1) instead of falling back to standard f32 iteration (Phase 2).
///
/// Strategy:
///   1. Fast path: if the viewport center is inside the set, use it
///   2. Otherwise: sample a 15×15 grid across 80% of the viewport,
///      pick the candidate with the highest escape iteration count
///   3. Early exit as soon as an in-set point is found
///
/// Returns (ref_point, ref_pixel_offset):
///   ref_point: the complex-plane coordinate for the reference orbit
///   ref_pixel_offset: offset from widget center in PHYSICAL pixels
///                     (zero when viewport center is used)
fn select_reference_point(
    viewport_center: DVec2,
    scale_per_logical_px: f64,
    bounds: &Rectangle,
    scale_factor: f32,
    max_iter: u32,
) -> (DVec2, Vec2) {
    // Fast path: check viewport center first
    let center_iters = probe_escape_count(viewport_center, max_iter);
    if center_iters == max_iter {
        return (viewport_center, Vec2::ZERO);
    }

    let half_w = bounds.width * 0.5;
    let half_h = bounds.height * 0.5;

    let mut best_point = viewport_center;
    let mut best_iters = center_iters;
    let mut best_offset = Vec2::ZERO;

    let grid_size: u32 = 15; // 15×15 = 225 candidates

    for gy in 0..grid_size {
        for gx in 0..grid_size {
            // Normalized grid positions: -0.8 to +0.8 (avoid extreme edges
            // so the reference point isn't too far from any visible pixel)
            let nx = (gx as f32 / (grid_size - 1) as f32) * 1.6 - 0.8;
            let ny = (gy as f32 / (grid_size - 1) as f32) * 1.6 - 0.8;

            // Offset from widget center in logical pixels
            let offset_lx = nx * half_w;
            let offset_ly = ny * half_h;

            // Candidate complex-plane coordinate
            let candidate = DVec2::new(
                viewport_center.x + offset_lx as f64 * scale_per_logical_px,
                viewport_center.y + offset_ly as f64 * scale_per_logical_px,
            );

            let iters = probe_escape_count(candidate, max_iter);

            if iters > best_iters {
                best_iters = iters;
                best_point = candidate;
                best_offset = Vec2::new(
                    offset_lx * scale_factor,
                    offset_ly * scale_factor,
                );

                // Early exit: found a point inside the set
                if iters == max_iter {
                    return (best_point, best_offset);
                }
            }
        }
    }

    (best_point, best_offset)
}

/// Compute the reference orbit at f64 precision.
///
/// This is the ONE place where we need high precision — iterating
/// Z_{n+1} = Z_n² + C_ref at the chosen reference point. The orbit
/// values are stored as f32 for the GPU (the GPU only uses them as
/// coefficients in the delta equation, where f32 is sufficient).
///
/// Returns (orbit, ref_iters):
///   orbit: Vec of [re, im] f32 pairs — the reference orbit X_0..X_{N-1}
///   ref_iters: how many iterations before the reference escaped
///              (equals max_iter if it never escaped)
fn compute_reference_orbit(center: DVec2, max_iter: u32) -> (Vec<[f32; 2]>, u32) {
    let mut orbit = Vec::with_capacity(max_iter as usize);
    let c_re = center.x;
    let c_im = center.y;
    let mut z_re = 0.0_f64;
    let mut z_im = 0.0_f64;

    for i in 0..max_iter {
        // Store current Z as f32 for the GPU
        orbit.push([z_re as f32, z_im as f32]);

        // Check escape
        if z_re * z_re + z_im * z_im > 65536.0 {
            return (orbit, i);
        }

        // Z_{n+1} = Z_n² + C  (f64 precision)
        let new_re = z_re * z_re - z_im * z_im + c_re;
        let new_im = 2.0 * z_re * z_im + c_im;
        z_re = new_re;
        z_im = new_im;
    }

    (orbit, max_iter)
}

impl shader::Primitive for FragmentShaderPrimitive {
    type Pipeline = FragmentShaderPipeline;

    fn prepare(
        &self,
        pipeline: &mut Self::Pipeline,
        _device: &wgpu::Device,
        queue: &wgpu::Queue,
        bounds: &Rectangle,
        viewport: &Viewport,
    ) {
        let sf = viewport.scale_factor() as f32;
        let scale_per_logical_px = self.controls.scale();

        // Find the best reference point — one that stays inside the set
        // (or at least has the longest orbit) within the visible viewport.
        // Probe at a capped iteration count (1000) for speed — if a candidate
        // survives 1000 iterations, it's almost certainly a good reference.
        // The full orbit computation below will reveal the true escape time.
        let max_iter = self.controls.max_iter();
        let probe_iter = max_iter.min(5000);
        let (ref_point, ref_offset_physical) = select_reference_point(
            self.controls.center,
            scale_per_logical_px,
            bounds,
            sf,
            probe_iter,
        );

        // center_px: the physical pixel where Δc = 0 in the shader.
        // Start from the widget's visual center, then offset to the
        // reference point's screen position.
        let widget_center_px = Vec2::new(
            (bounds.x + bounds.width * 0.5) * sf,
            (bounds.y + bounds.height * 0.5) * sf,
        );
        let center_px = widget_center_px + ref_offset_physical;

        // Compute reference orbit at the selected point (f64 precision)
        let (orbit, ref_iters) =
            compute_reference_orbit(ref_point, max_iter);

        let uniforms = Uniforms {
            center_px,
            // scale converts physical pixel offset → complex-plane distance.
            // Controls::scale() is per logical pixel, so divide by scale_factor.
            scale: scale_per_logical_px as f32 / sf,
            max_iter,
            ref_iters,
            ref_center_re: ref_point.x as f32,
            ref_center_im: ref_point.y as f32,
            _pad: 0,
        };
        pipeline.update(queue, &uniforms, &orbit);
    }

    fn render(
        &self,
        pipeline: &Self::Pipeline,
        encoder: &mut wgpu::CommandEncoder,
        target: &wgpu::TextureView,
        clip_bounds: &Rectangle<u32>,
    ) {
        pipeline.render(target, encoder, *clip_bounds);
    }
}
