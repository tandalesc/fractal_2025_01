mod fractal;

use crate::fractal::widget::FractalWidget;

fn main() -> iced::Result {
    // iced::run uses Default::default() to create initial state
    iced::run(FractalWidget::update, FractalWidget::view)
}
