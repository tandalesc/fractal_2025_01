use glam::DVec2;
use iced::{
    Alignment, Element, Length,
    widget::{column, row, shader, slider, text},
};

use super::{
    constants::*,
    primitives::{controls::Message, program::FragmentShaderProgram},
};

pub struct FractalWidget {
    program: FragmentShaderProgram,
}

impl Default for FractalWidget {
    fn default() -> Self {
        Self::new()
    }
}

impl FractalWidget {
    pub fn new() -> Self {
        Self {
            program: FragmentShaderProgram::new(),
        }
    }

    pub fn view(&self) -> Element<'_, Message> {
        let computed_iters = self.program.controls.max_iter();

        let controls = row![
            control_group(
                format!("Quality ({computed_iters} iters)"),
                slider(
                    ITER_SCALE_MIN..=ITER_SCALE_MAX,
                    self.program.controls.iter_scale,
                    move |s| { Message::UpdateIterScale(s) }
                )
                .step(0.05)
                .width(Length::Fill)
            ),
            control_group(
                "Zoom".to_string(),
                slider(
                    ZOOM_MIN..=ZOOM_MAX,
                    self.program.controls.zoom,
                    move |zoom| { Message::UpdateZoom(zoom) }
                )
                .step(0.01)
                .width(Length::Fill)
            ),
        ]
        .padding(10)
        .spacing(10);

        let shader = shader(&self.program)
            .width(Length::Fill)
            .height(Length::Fill);

        column![shader, controls]
            .align_x(Alignment::Center)
            .width(Length::Fill)
            .height(Length::Fill)
            .into()
    }

    pub fn update(&mut self, message: Message) {
        match message {
            Message::UpdateIterScale(scale) => {
                self.program.controls.iter_scale = scale;
            }
            Message::UpdateZoom(zoom) => {
                self.program.controls.zoom = zoom;
            }
            Message::PanningDelta(delta) => {
                // delta is in logical pixels (f32) — cast to f64,
                // multiply by scale (f64, per logical pixel) for complex-plane offset
                let scale = self.program.controls.scale();
                self.program.controls.center -=
                    DVec2::new(delta.x as f64, delta.y as f64) * scale;
            }
            Message::ZoomDelta(pos, bounds, delta) => {
                let delta = delta * ZOOM_WHEEL_SCALE;
                let prev_scale = self.program.controls.scale();
                let prev_zoom = self.program.controls.zoom;
                self.program.controls.zoom = (prev_zoom + delta).max(ZOOM_MIN).min(ZOOM_MAX);

                // Adjust center so the point under the cursor stays fixed.
                // pos is relative to widget origin (logical pixels via position_in).
                // vec is offset from widget center in logical pixels.
                // Multiply by scale (per logical pixel) to get complex-plane offset.
                let vec_x = (pos.x - bounds.width * 0.5) as f64;
                let vec_y = (pos.y - bounds.height * 0.5) as f64;
                let new_scale = self.program.controls.scale();
                self.program.controls.center +=
                    DVec2::new(vec_x, vec_y) * (prev_scale - new_scale);
            }
        }
    }
}

fn control_group<'a>(
    label: String,
    control: impl Into<Element<'a, Message>>,
) -> Element<'a, Message> {
    row![text(label), control.into()].spacing(10).into()
}
