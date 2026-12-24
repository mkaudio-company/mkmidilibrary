//! Staff rendering element

use std::any::Any;

use mkgraphic::prelude::*;
use mkgraphic::support::canvas::Canvas;

use super::config::{ColorScheme, StaffConfig};
use super::{LEDGER_EXTENSION, rgba, stroke_line};

/// A graphical element representing a musical staff
#[derive(Debug, Clone)]
pub struct StaffElement {
    /// Staff configuration
    config: StaffConfig,
    /// Width of the staff
    width: f32,
    /// X position
    x: f32,
    /// Y position (center of staff)
    y: f32,
}

impl StaffElement {
    /// Create a new staff element
    pub fn new(width: f32) -> Self {
        Self {
            config: StaffConfig::default(),
            width,
            x: 0.0,
            y: 0.0,
        }
    }

    /// Create with custom configuration
    pub fn with_config(width: f32, config: StaffConfig) -> Self {
        Self {
            config,
            width,
            x: 0.0,
            y: 0.0,
        }
    }

    /// Set the position
    pub fn set_position(&mut self, x: f32, y: f32) {
        self.x = x;
        self.y = y;
    }

    /// Get the Y position of a staff line (0 = top line)
    pub fn line_y(&self, line: u8) -> f32 {
        self.y - (self.config.height / 2.0) + (line as f32 * self.config.space)
    }

    /// Get the Y position for a staff position (-4 to 4 for standard 5-line staff)
    pub fn position_y(&self, position: i8) -> f32 {
        self.y - (position as f32 * self.config.space / 2.0)
    }

    /// Draw the staff to a canvas
    pub fn draw_to_canvas(&self, canvas: &mut Canvas, colors: &(f32, f32, f32, f32)) {
        let color = rgba(colors);
        canvas.stroke_style(color);
        canvas.line_width(self.config.line_width);

        let top_y = self.y - self.config.height / 2.0;

        for i in 0..self.config.lines {
            let y = top_y + (i as f32 * self.config.space);
            stroke_line(canvas, &[(self.x, y), (self.x + self.width, y)]);
        }
    }

    /// Draw ledger lines for a position outside the staff
    pub fn draw_ledger_lines(
        &self,
        canvas: &mut Canvas,
        position: i8,
        x: f32,
        note_width: f32,
        colors: &(f32, f32, f32, f32),
    ) {
        let color = rgba(colors);
        canvas.stroke_style(color);
        canvas.line_width(self.config.line_width);

        let ledger_start = x - LEDGER_EXTENSION;
        let ledger_end = x + note_width + LEDGER_EXTENSION;

        // Every other position from the first line outside the staff
        let edge = self.config.lines as i8 - 1;
        for distance in (edge + 2..=position.saturating_abs()).step_by(2) {
            let y = self.position_y(distance * position.signum());
            stroke_line(canvas, &[(ledger_start, y), (ledger_end, y)]);
        }
    }
}

impl Element for StaffElement {
    fn limits(&self, _ctx: &BasicContext) -> ViewLimits {
        ViewLimits::fixed(self.width, self.config.height)
    }

    fn draw(&self, ctx: &Context) {
        let mut staff = self.clone();
        staff.set_position(ctx.bounds.left, ctx.bounds.center().y);
        staff.draw_to_canvas(
            &mut ctx.canvas.borrow_mut(),
            &ColorScheme::default().staff_lines,
        );
    }

    fn as_any(&self) -> &dyn Any {
        self
    }

    fn as_any_mut(&mut self) -> &mut dyn Any {
        self
    }
}

/// Draw a bar line
pub fn draw_bar_line(
    canvas: &mut Canvas,
    x: f32,
    top_y: f32,
    bottom_y: f32,
    width: f32,
    colors: &(f32, f32, f32, f32),
) {
    let color = rgba(colors);
    canvas.stroke_style(color);
    canvas.line_width(width);

    stroke_line(canvas, &[(x, top_y), (x, bottom_y)]);
}

/// Draw a double bar line. `widths` is `(thin_width, thick_width, spacing)`
/// between the two lines.
pub fn draw_double_bar_line(
    canvas: &mut Canvas,
    x: f32,
    top_y: f32,
    bottom_y: f32,
    widths: (f32, f32, f32),
    colors: &(f32, f32, f32, f32),
) {
    let (thin_width, thick_width, spacing) = widths;
    let color = rgba(colors);

    // Thin line
    canvas.stroke_style(color);
    canvas.line_width(thin_width);
    stroke_line(canvas, &[(x, top_y), (x, bottom_y)]);

    // Thick line
    canvas.line_width(thick_width);
    stroke_line(canvas, &[(x + spacing, top_y), (x + spacing, bottom_y)]);
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::render::STAFF_HEIGHT;

    #[test]
    fn test_staff_element_creation() {
        let staff = StaffElement::new(400.0);
        assert_eq!(staff.width, 400.0);
    }

    #[test]
    fn test_staff_line_positions() {
        let mut staff = StaffElement::new(400.0);
        staff.set_position(0.0, 100.0);

        // Top line should be at y - height/2
        let top_y = staff.line_y(0);
        assert!((top_y - (100.0 - STAFF_HEIGHT / 2.0)).abs() < 0.01);
    }
}
