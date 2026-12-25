//! Note rendering element

use std::any::Any;

use mkgraphic::prelude::*;
use mkgraphic::support::canvas::Canvas;

use super::config::{NoteConfig, RenderConfig};
use super::{STAFF_SPACE, StaffPosition, fill_circle, rgba, stroke_circle, stroke_line};
use crate::core::{DurationType, Note};

/// A graphical element representing a musical note
#[derive(Debug, Clone)]
pub struct NoteElement {
    /// The note to render
    note: Note,
    /// Staff position
    position: StaffPosition,
    /// X coordinate
    x: f32,
    /// Y coordinate (staff center)
    staff_y: f32,
    /// Whether the note is selected
    selected: bool,
    /// Whether the accidental is drawn, if not only for an altered note
    show_accidental: Option<bool>,
    /// Whether the stem points up, if not given by the position
    stem_up: Option<bool>,
    /// Whether the flags are drawn
    show_flags: bool,
}

impl NoteElement {
    /// Create a new note element
    pub fn new(note: Note, position: StaffPosition) -> Self {
        Self {
            note,
            position,
            x: 0.0,
            staff_y: 0.0,
            selected: false,
            show_accidental: None,
            stem_up: None,
            show_flags: true,
        }
    }

    /// Set the position
    pub fn set_position(&mut self, x: f32, staff_y: f32) {
        self.x = x;
        self.staff_y = staff_y;
    }

    /// Set selected state
    pub fn set_selected(&mut self, selected: bool) {
        self.selected = selected;
    }

    /// Set whether the accidental is drawn. If it is, a note without one gets
    /// a natural sign. By default, all altered notes have theirs.
    pub fn set_show_accidental(&mut self, show: bool) {
        self.show_accidental = Some(show);
    }

    /// Set the stem direction. By default, it is up for notes up to the
    /// middle line.
    pub fn set_stem_up(&mut self, stem_up: bool) {
        self.stem_up = Some(stem_up);
    }

    /// Set whether the flags of short notes are drawn. In a chord, only one
    /// note has them.
    pub fn set_show_flags(&mut self, show: bool) {
        self.show_flags = show;
    }

    /// Whether the stem points up
    fn is_stem_up(&self) -> bool {
        self.stem_up.unwrap_or(self.position.position <= 0)
    }

    /// Get the X position of the stem
    fn stem_x(&self, config: &NoteConfig) -> f32 {
        if self.is_stem_up() {
            self.x + config.head_width - config.stem_width / 2.0
        } else {
            self.x + config.stem_width / 2.0
        }
    }

    /// Get the note Y position
    fn note_y(&self) -> f32 {
        self.staff_y + self.position.to_y(STAFF_SPACE)
    }

    /// Draw the note to a canvas
    pub fn draw_to_canvas(&self, canvas: &mut Canvas, config: &RenderConfig) {
        let y = self.note_y();
        let colors = if self.selected {
            &config.colors.selected
        } else {
            &config.colors.notes
        };

        // Draw accidental if present
        if self
            .show_accidental
            .unwrap_or(self.position.accidental != 0)
        {
            let x = self.x - config.note.accidental_spacing;
            let colors = &config.colors.accidentals;
            draw_accidental(canvas, self.position.accidental, x, y, colors);
        }

        // Draw notehead
        self.draw_notehead(canvas, y, colors, &config.note);

        // Draw stem if needed
        if self.needs_stem() {
            self.draw_stem(canvas, y, colors, &config.note);
        }

        // Draw flags or beams for eighth notes and shorter
        if self.show_flags {
            self.draw_flags(canvas, y, colors, &config.note);
        }

        // Draw dots
        let dots = self.note.duration().dots();
        if dots > 0 {
            self.draw_dots(canvas, y, dots, colors, &config.note);
        }
    }

    /// Check if the note needs a stem
    fn needs_stem(&self) -> bool {
        !matches!(
            self.note.duration().type_(),
            Some(DurationType::Whole) | Some(DurationType::Breve) | None
        )
    }

    /// Get the number of flags needed
    fn flag_count(&self) -> u8 {
        match self.note.duration().type_() {
            Some(DurationType::Eighth) => 1,
            Some(DurationType::N16th) => 2,
            Some(DurationType::N32nd) => 3,
            Some(DurationType::N64th) => 4,
            Some(DurationType::N128th) => 5,
            _ => 0,
        }
    }

    /// Draw the notehead
    fn draw_notehead(
        &self,
        canvas: &mut Canvas,
        y: f32,
        colors: &(f32, f32, f32, f32),
        config: &NoteConfig,
    ) {
        let color = rgba(colors);
        let is_filled = self.is_filled_notehead();

        let half_width = config.head_width / 2.0;
        let half_height = config.head_height / 2.0;

        let cx = self.x + half_width;
        let cy = y;

        // Draw filled or hollow notehead
        if is_filled {
            canvas.fill_style(color);
            fill_circle(canvas, (cx, cy), half_height * 0.9);
        } else {
            // Hollow notehead (half note, whole note)
            canvas.stroke_style(color);
            canvas.line_width(1.5);
            stroke_circle(canvas, (cx, cy), half_height * 0.9);
        }
    }

    /// Check if the notehead should be filled
    fn is_filled_notehead(&self) -> bool {
        !matches!(
            self.note.duration().type_(),
            Some(DurationType::Whole) | Some(DurationType::Breve) | Some(DurationType::Half)
        )
    }

    /// Draw the stem
    fn draw_stem(
        &self,
        canvas: &mut Canvas,
        y: f32,
        colors: &(f32, f32, f32, f32),
        config: &NoteConfig,
    ) {
        let color = rgba(colors);
        canvas.stroke_style(color);
        canvas.line_width(config.stem_width);

        let stem_up = self.is_stem_up();
        let stem_x = self.stem_x(config);
        let stem_y1 = y;
        let stem_y2 = if stem_up {
            y - config.stem_height
        } else {
            y + config.stem_height
        };

        stroke_line(canvas, &[(stem_x, stem_y1), (stem_x, stem_y2)]);
    }

    /// Draw flags for eighth notes and shorter
    fn draw_flags(
        &self,
        canvas: &mut Canvas,
        y: f32,
        colors: &(f32, f32, f32, f32),
        config: &NoteConfig,
    ) {
        let color = rgba(colors);
        let num_flags = self.flag_count();
        if num_flags == 0 {
            return;
        }

        canvas.fill_style(color);
        canvas.stroke_style(color);
        canvas.line_width(1.5);

        let stem_up = self.is_stem_up();
        let stem_x = self.stem_x(config);
        let flag_spacing = STAFF_SPACE * 0.8;

        for i in 0..num_flags {
            let flag_y_start = if stem_up {
                y - config.stem_height + (i as f32 * flag_spacing)
            } else {
                y + config.stem_height - (i as f32 * flag_spacing)
            };

            // Draw simple flag (curved line)
            canvas.begin_path();
            canvas.move_to(Point::new(stem_x, flag_y_start));

            let flag_direction = if stem_up { 1.0 } else { -1.0 };
            let flag_end_x = stem_x + config.flag_width;
            let flag_end_y = flag_y_start + flag_direction * STAFF_SPACE;

            canvas.line_to(Point::new(flag_end_x, flag_end_y));
            canvas.stroke();
        }
    }

    /// Draw dots for dotted notes
    fn draw_dots(
        &self,
        canvas: &mut Canvas,
        y: f32,
        dots: u8,
        colors: &(f32, f32, f32, f32),
        config: &NoteConfig,
    ) {
        let color = rgba(colors);
        canvas.fill_style(color);

        let dot_x_start = self.x + config.head_width + config.dot_spacing;

        // Adjust y if on a line (move dot to space above)
        let dot_y = if self.position.position % 2 == 0 {
            y - STAFF_SPACE / 4.0
        } else {
            y
        };

        for i in 0..dots {
            let dot_x = dot_x_start + (i as f32 * config.dot_spacing * 2.0);
            fill_circle(canvas, (dot_x, dot_y), config.dot_radius);
        }
    }
}

/// Draw the accidental that alters by the given semitones (0 = natural)
pub(super) fn draw_accidental(
    canvas: &mut Canvas,
    alter: i8,
    x: f32,
    y: f32,
    colors: &(f32, f32, f32, f32),
) {
    let color = rgba(colors);
    canvas.stroke_style(color);
    canvas.fill_style(color);
    canvas.line_width(1.0);

    match alter {
        1 => draw_sharp(canvas, x, y),
        -1 => draw_flat(canvas, x, y),
        2 => draw_double_sharp(canvas, x, y),
        -2 => draw_double_flat(canvas, x, y),
        0 => draw_natural(canvas, x, y),
        _ => {}
    }
}

fn draw_sharp(canvas: &mut Canvas, x: f32, y: f32) {
    let h = STAFF_SPACE * 1.5;
    let w = STAFF_SPACE * 0.6;

    // Vertical lines
    stroke_line(
        canvas,
        &[(x - w / 4.0, y - h / 2.0), (x - w / 4.0, y + h / 2.0)],
    );

    stroke_line(
        canvas,
        &[(x + w / 4.0, y - h / 2.0), (x + w / 4.0, y + h / 2.0)],
    );

    // Horizontal lines (slightly slanted)
    canvas.line_width(2.0);
    stroke_line(
        canvas,
        &[
            (x - w / 2.0, y - STAFF_SPACE / 4.0 + 1.0),
            (x + w / 2.0, y - STAFF_SPACE / 4.0 - 1.0),
        ],
    );

    stroke_line(
        canvas,
        &[
            (x - w / 2.0, y + STAFF_SPACE / 4.0 + 1.0),
            (x + w / 2.0, y + STAFF_SPACE / 4.0 - 1.0),
        ],
    );
}

fn draw_flat(canvas: &mut Canvas, x: f32, y: f32) {
    let h = STAFF_SPACE * 1.5;

    // Vertical line
    stroke_line(canvas, &[(x, y - h / 2.0), (x, y + STAFF_SPACE / 3.0)]);

    // Curved part (simplified)
    stroke_line(
        canvas,
        &[
            (x, y),
            (x + STAFF_SPACE * 0.4, y - STAFF_SPACE / 4.0),
            (x, y + STAFF_SPACE / 3.0),
        ],
    );
}

fn draw_natural(canvas: &mut Canvas, x: f32, y: f32) {
    let h = STAFF_SPACE * 1.2;
    let w = STAFF_SPACE * 0.4;

    // Vertical lines
    stroke_line(
        canvas,
        &[
            (x - w / 2.0, y - h / 2.0),
            (x - w / 2.0, y + STAFF_SPACE / 4.0),
        ],
    );

    stroke_line(
        canvas,
        &[
            (x + w / 2.0, y - STAFF_SPACE / 4.0),
            (x + w / 2.0, y + h / 2.0),
        ],
    );

    // Horizontal lines
    canvas.line_width(2.0);
    stroke_line(
        canvas,
        &[
            (x - w / 2.0, y - STAFF_SPACE / 4.0),
            (x + w / 2.0, y - STAFF_SPACE / 4.0),
        ],
    );

    stroke_line(
        canvas,
        &[
            (x - w / 2.0, y + STAFF_SPACE / 4.0),
            (x + w / 2.0, y + STAFF_SPACE / 4.0),
        ],
    );
}

fn draw_double_sharp(canvas: &mut Canvas, x: f32, y: f32) {
    let size = STAFF_SPACE * 0.4;

    // X shape
    canvas.line_width(2.0);
    stroke_line(canvas, &[(x - size, y - size), (x + size, y + size)]);

    stroke_line(canvas, &[(x + size, y - size), (x - size, y + size)]);
}

fn draw_double_flat(canvas: &mut Canvas, x: f32, y: f32) {
    // Two flats side by side
    draw_flat(canvas, x - STAFF_SPACE * 0.3, y);
    draw_flat(canvas, x + STAFF_SPACE * 0.3, y);
}

impl Element for NoteElement {
    fn limits(&self, _ctx: &BasicContext) -> ViewLimits {
        let config = NoteConfig::default();
        ViewLimits::fixed(
            config.head_width + config.accidental_spacing,
            config.stem_height + config.head_height,
        )
    }

    fn draw(&self, ctx: &Context) {
        let config = RenderConfig::default();
        // The head is at the end of the stem.
        let inset = config.note.head_height / 2.0;
        let y = if self.is_stem_up() {
            ctx.bounds.bottom - inset
        } else {
            ctx.bounds.top + inset
        };
        let mut note = self.clone();
        note.set_position(
            ctx.bounds.left + config.note.accidental_spacing,
            y - self.position.to_y(STAFF_SPACE),
        );
        note.draw_to_canvas(&mut ctx.canvas.borrow_mut(), &config);
    }

    fn as_any(&self) -> &dyn Any {
        self
    }

    fn as_any_mut(&mut self) -> &mut dyn Any {
        self
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::core::{Pitch, Step};

    #[test]
    fn test_note_element_creation() {
        let pitch = Pitch::from_parts(Step::C, Some(4), None);
        let note = Note::quarter(pitch);
        let position = StaffPosition::new(0, 0);
        let element = NoteElement::new(note, position);

        assert!(!element.selected);
    }
}
