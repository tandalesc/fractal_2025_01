// ============================================================
// Perturbation theory Mandelbrot shader
// ============================================================
//
// Instead of computing Z = Z² + C at high precision per-pixel,
// we compute ONE reference orbit X_n at f64 on the CPU, then
// each pixel only tracks its tiny delta: δ_n = Z_n - X_n.
//
// The delta recurrence (derived by substituting Z = X + δ):
//   δ_{n+1} = 2·X_n·δ_n + δ_n² + Δc
//
// where Δc = C_pixel - C_ref (constant per pixel).
//
// Since δ_n and Δc are tiny (pixel-to-pixel differences),
// f32 is plenty. No emulated doubles needed.
//
// Two exit conditions from Phase 1 (perturbation):
//   1. Escape: |Z|² > bailout  → color immediately
//   2. Reference exhausted      → fall back to Phase 2
//
// Periodicity checking (Brent's cycle detection) detects
// in-set pixels early by recognizing when the orbit enters
// a cycle, avoiding the full max_iter cost.

struct Uniforms {
	center_px: vec2f,    // reference point in physical pixels (where Δc = 0)
	scale: f32,          // complex-plane distance per physical pixel
	max_iter: u32,
	ref_iters: u32,
	ref_center_re: f32,
	ref_center_im: f32,
	_pad: u32,
}

@group(0) @binding(0) var<uniform> uniforms: Uniforms;
@group(0) @binding(1) var<storage, read> ref_orbit: array<vec2f>;

struct VertexIn {
	@builtin(vertex_index) vertex_index: u32,
}

struct VertexOut {
	@builtin(position) position: vec4f,
}

@vertex
fn vs_main(in: VertexIn) -> VertexOut {
	let uv = vec2f(vec2u((in.vertex_index << 1) & 2, in.vertex_index & 2));
	let position = vec4f(uv * 2. - 1., 0., 1.);
	return VertexOut(position);
}

// Cosine palette (Inigo Quilez): smooth cyclic colors from a scalar.
fn palette(t: f32) -> vec3f {
	let a = vec3f(0.5, 0.5, 0.5);
	let b = vec3f(0.5, 0.5, 0.5);
	let c = vec3f(1.0, 1.0, 1.0);
	let d = vec3f(0.0, 0.33, 0.67);
	return a + b * cos(6.28318 * (c * t + d));
}

@fragment
fn fs_main(in: VertexOut) -> @location(0) vec4f {
	// Δc = pixel's offset from the reference point in the complex plane.
	// center_px is the physical pixel coordinate of the reference point,
	// so pixel_offset is zero at the reference point and scales linearly.
	let pixel_offset = in.position.xy - uniforms.center_px;
	let dc_re = pixel_offset.x * uniforms.scale;
	let dc_im = pixel_offset.y * uniforms.scale;

	// Delta starts at zero: δ_0 = Z_0 - X_0 = 0 - 0 = 0
	var d_re: f32 = 0.0;
	var d_im: f32 = 0.0;
	var i: u32 = 0;

	// Z = X + δ, tracked at function scope for unified coloring
	var z_re: f32 = 0.0;
	var z_im: f32 = 0.0;
	var escaped: bool = false;

	// Periodicity checking (Brent's cycle detection).
	// If Z returns to a previously saved value, the orbit is periodic
	// and the point is in the Mandelbrot set — bail out immediately.
	// The check interval doubles each time (1, 2, 4, 8, ...) to catch
	// any period length efficiently.
	var period_re: f32 = 0.0;
	var period_im: f32 = 0.0;
	var period_len: u32 = 1u;
	var period_count: u32 = 0u;

	// --- Phase 1: Perturbation iteration (while reference orbit exists) ---
	for (; i < uniforms.ref_iters; i = i + 1) {
		let X = ref_orbit[i];

		// Z_n = X_n + δ_n
		z_re = X.x + d_re;
		z_im = X.y + d_im;

		// Check escape
		if (z_re * z_re + z_im * z_im > 65536.0) {
			escaped = true;
			break;
		}

		// Periodicity check: has Z returned to a saved value?
		if (i > 0u) {
			let dz_re = z_re - period_re;
			let dz_im = z_im - period_im;
			if (dz_re * dz_re + dz_im * dz_im < 1e-12) {
				return vec4f(0.0, 0.0, 0.0, 1.0); // periodic → in the set
			}
		}
		period_count = period_count + 1u;
		if (period_count >= period_len) {
			period_count = 0u;
			period_len = period_len * 2u;
			period_re = z_re;
			period_im = z_im;
		}

		// δ_{n+1} = 2·X_n·δ_n + δ_n² + Δc
		let new_d_re = 2.0 * (X.x * d_re - X.y * d_im)
		             + (d_re * d_re - d_im * d_im)
		             + dc_re;
		let new_d_im = 2.0 * (X.x * d_im + X.y * d_re)
		             + 2.0 * d_re * d_im
		             + dc_im;
		d_re = new_d_re;
		d_im = new_d_im;
	}

	// --- Phase 2: Standard iteration fallback ---
	// Enter when reference orbit exhausted but this pixel hasn't escaped.
	// Reconstruct absolute Z and C, then continue with plain f32 iteration.
	if (!escaped && i < uniforms.max_iter) {
		// Reconstruct Z = X_{ref_iters} + δ_{ref_iters}.
		// ref_orbit[ref_iters] is X at the escape point (pushed before
		// the escape check in compute_reference_orbit).
		let last_x = ref_orbit[uniforms.ref_iters];
		z_re = last_x.x + d_re;
		z_im = last_x.y + d_im;

		// C_pixel = C_ref + Δc (f32 — fine for standard iteration)
		let c_re = uniforms.ref_center_re + dc_re;
		let c_im = uniforms.ref_center_im + dc_im;

		// Reset periodicity state for Phase 2
		var p2_re: f32 = z_re;
		var p2_im: f32 = z_im;
		var p2_len: u32 = 1u;
		var p2_count: u32 = 0u;

		// Continue standard Mandelbrot iteration
		for (; i < uniforms.max_iter; i = i + 1) {
			if (z_re * z_re + z_im * z_im > 65536.0) {
				escaped = true;
				break;
			}

			// Periodicity check
			let dz_re = z_re - p2_re;
			let dz_im = z_im - p2_im;
			if (dz_re * dz_re + dz_im * dz_im < 1e-12) {
				return vec4f(0.0, 0.0, 0.0, 1.0);
			}
			p2_count = p2_count + 1u;
			if (p2_count >= p2_len) {
				p2_count = 0u;
				p2_len = p2_len * 2u;
				p2_re = z_re;
				p2_im = z_im;
			}

			let new_re = z_re * z_re - z_im * z_im + c_re;
			let new_im = 2.0 * z_re * z_im + c_im;
			z_re = new_re;
			z_im = new_im;
		}
	}

	// --- Unified coloring ---
	// Didn't escape after max_iter → in the set
	if (i >= uniforms.max_iter) {
		return vec4f(0.0, 0.0, 0.0, 1.0);
	}

	// Smooth coloring from the escaped Z value
	let mag_sq = z_re * z_re + z_im * z_im;
	let smooth_i = f32(i) + 1.0 - log2(log2(mag_sq)) / log2(2.0);
	return vec4f(palette(smooth_i * 0.05), 1.0);
}
