# Fractal Renderer: Architecture & Roadmap

A GPU-accelerated Mandelbrot set renderer built with Rust, iced 0.14, and wgpu 27.
Uses **perturbation theory** to achieve deep zoom on commodity GPUs without
emulated double-precision arithmetic.

---

## What We Built

### Core Architecture

```
User Input (mouse/sliders)
        │
        ▼
    Controls          — zoom level, center (f64), quality multiplier
        │
        ▼
FragmentShaderPrimitive::prepare()
   ├─ select_reference_point()   — 15×15 grid probe, picks longest-orbit candidate
   ├─ compute_reference_orbit()  — f64 Mandelbrot orbit on CPU, stored as f32
   └─ build Uniforms             — center_px, scale, ref_center, ref_iters
        │
        ▼
    Pipeline::update()           — upload uniforms + orbit buffer to GPU
        │
        ▼
    fractal.wgsl (fragment shader)
   ├─ Phase 1: perturbation      — δ_{n+1} = 2·X_n·δ_n + δ_n² + Δc
   ├─ Phase 2: standard fallback — Z = Z² + C when reference exhausts
   ├─ Periodicity detection       — Brent's cycle detection, early bailout
   └─ Smooth coloring             — cosine palette (Inigo Quilez)
```

### Perturbation Theory

Instead of computing `Z = Z² + C` at high precision per-pixel, we compute
**one reference orbit** `X_n` at f64 on the CPU. Each GPU pixel only tracks its
tiny delta from the reference:

```
δ_{n+1} = 2·X_n·δ_n + δ_n² + Δc
```

where `Δc = C_pixel - C_ref` is the pixel's offset from the reference point in
the complex plane. Since `δ_n` and `Δc` are small (pixel-to-pixel differences),
**f32 is sufficient** — no emulated doubles needed.

**Why not emulated doubles?** Apple's Metal backend in wgpu enables fast-math
by default (`MTLCompileOptions::fastMathEnabled = YES`), which breaks the
error-free transformations (TwoSum, TwoProd, Veltkamp split) that double-single
arithmetic depends on. Perturbation theory sidesteps this entirely by keeping
all high-precision work on the CPU.

### Automatic Reference Point Selection

The quality of perturbation theory depends heavily on the reference orbit.
An ideal reference point is **inside the Mandelbrot set** (never escapes),
so its orbit covers all iterations and every pixel can use Phase 1.

Our approach:
1. **Fast path**: probe the viewport center first
2. **Grid search**: sample a 15×15 grid (225 candidates) across 80% of the viewport
3. **Early exit**: stop immediately when an in-set point is found
4. **Best fallback**: otherwise pick the candidate with the longest orbit
5. **Probe cap**: limited to min(max_iter, 5000) for responsiveness

### Auto-Scaling Iterations

Iteration count scales automatically with zoom depth:

```
max_iter = 200 × (zoom / 2)^1.5 × quality_multiplier
```

Clamped to [200, 30000]. The quality slider (0.25× to 4×) lets the user
trade speed for detail. At zoom level 40, the formula gives ~1800 base
iterations — enough to resolve fine detail without wasting cycles at low zoom.

### Periodicity Detection (Brent's Cycle Detection)

Points inside the Mandelbrot set never escape and would run the full max_iter.
Brent's algorithm detects when the orbit enters a cycle:

- Save a reference value, compare subsequent values against it
- Double the check interval each time (1, 2, 4, 8, ...) to catch any period
- When `|Z_n - Z_saved|² < ε`, the orbit is periodic → bail out as black

This runs in both Phase 1 (perturbation) and Phase 2 (standard), with
independent state for each phase.

### Phase 2 Fallback

When the reference orbit escapes before a pixel does, we reconstruct
`Z = X_{ref_iters} + δ_{ref_iters}` and continue with standard f32 iteration.
This handles pixels deep in the set when the reference point is near the
boundary.

### Rendering Pipeline

- **Full-screen triangle**: single triangle covering the viewport (3 vertices,
  no index buffer) — more efficient than a quad
- **Uniform buffer**: 32 bytes — center_px, scale, max_iter, ref_iters,
  ref_center_re/im
- **Storage buffer**: orbit data, ITERS_MAX × 8 bytes (240KB at 30000) — each
  entry is a `vec2f` holding the reference orbit point

### Retina / HiDPI Handling

`@builtin(position)` in the fragment shader returns **physical pixel**
coordinates, not logical. We compute `center_px` from
`bounds × scale_factor` and divide the complex-plane scale by `scale_factor`
so perturbation deltas are correct on Retina displays.

---

## Key Files

| File | Role |
|------|------|
| `src/main.rs` | Entry point, `iced::run()` |
| `src/fractal/widget.rs` | iced widget, UI controls (quality/zoom sliders) |
| `src/fractal/constants.rs` | Zoom/iteration limits, defaults |
| `src/fractal/primitives/controls.rs` | User input state, coordinate math |
| `src/fractal/primitives/uniforms.rs` | GPU uniform buffer layout (32 bytes) |
| `src/fractal/primitives/pipeline.rs` | wgpu render pipeline, buffer management |
| `src/fractal/primitives/program.rs` | iced shader::Program, event dispatch |
| `src/fractal/primitives/shader_primitive.rs` | CPU↔GPU bridge, reference orbit computation |
| `src/fractal/primitives/shaders/fractal.wgsl` | GPU fragment shader |

---

## Roadmap: What Would Make This Better

### High Impact

- **Rebasing / series approximation**: when the perturbation delta grows large
  relative to the reference orbit (`|δ| > |X|`), the delta recurrence loses
  f32 precision. The fix is to **rebase** — precompute multiple reference orbits
  or use series approximation (BLA/SA) to restart the delta from a nearby
  reference. This is the single biggest quality improvement for deep zoom and
  is how production renderers (KFR, Kalles Fraktaler) handle it.

- **Arbitrary precision reference orbit**: replace f64 with a bignum library
  (e.g., `rug` / GMP) for the CPU reference orbit. f64 gives ~52 bits of
  mantissa, limiting meaningful zoom to ~2^52 (~4.5e15×). With arbitrary
  precision, you can zoom indefinitely. The GPU side stays f32 — only the
  reference orbit computation needs high precision.

- **Series approximation (SA)**: skip early iterations entirely by
  approximating `δ_n` as a polynomial in `Δc`. For deep zooms where thousands
  of early iterations are nearly identical across all pixels, SA can skip them
  in one shot. Combined with perturbation, this is how sub-second deep renders
  are achieved.

### Medium Impact

- **Smooth panning at deep zoom**: currently, panning recomputes the reference
  orbit every frame. Caching the orbit and only recomputing when the viewport
  moves beyond a threshold would make panning fluid.

- **Progressive rendering**: render at low iteration count first for instant
  feedback, then refine in the background. Especially useful at deep zoom
  where max_iter can be 10000+.

- **Multi-reference points**: instead of one reference orbit, compute several
  (e.g., one per quadrant). Each pixel uses the closest reference. This
  reduces the maximum delta magnitude and improves perturbation accuracy
  without full rebasing.

- **Distance estimation**: compute the distance from each pixel to the
  Mandelbrot set boundary. This enables anti-aliasing (sample more near
  edges), adaptive iteration counts, and artistic rendering effects.

- **Minimap / orbit visualization**: show the current orbit path, the
  reference point location, or a zoomed-out minimap for navigation context.

### Polish

- **Color palette selector**: let the user choose from several palettes or
  define custom ones. The cosine palette is versatile but more options would
  be nice.

- **Coordinate display**: show the current complex coordinate and zoom depth
  in the UI. Useful for sharing interesting locations.

- **Bookmark system**: save and recall interesting locations (center + zoom).

- **Export to image**: render at high resolution and save as PNG.

- **Keyboard controls**: arrow keys for panning, +/- for zoom, number keys
  for preset locations.

- **Julia set mode**: fix C and iterate Z from each pixel position instead.
  Toggle between Mandelbrot and Julia with a keypress, using the current
  center as the Julia parameter.

### Experimental

- **Compute shader**: move the iteration loop to a compute shader for more
  flexibility (shared memory, workgroup optimizations, histogram coloring).

- **Histogram coloring**: accumulate iteration counts across all pixels, then
  map colors by percentile rank rather than raw iteration count. Produces
  more uniform color distribution.

- **Buddhabrot rendering**: accumulate escaped orbit paths as a density map.
  Requires a fundamentally different approach (random sampling + accumulation
  buffer) but produces striking nebula-like images.

- **3D Mandelbulb**: extend to 3D using ray marching and distance estimation
  on the Mandelbulb (triplex algebra generalization). A much larger project
  but shares the same GPU pipeline architecture.
