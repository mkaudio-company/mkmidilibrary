//! Measure rendering element

use std::any::Any;

use mkgraphic::prelude::*;
use mkgraphic::support::canvas::Canvas;
use num::{ToPrimitive, Zero};

use super::config::RenderConfig;
use super::note::{NoteElement, draw_accidental};
use super::staff::{StaffElement, draw_bar_line, draw_double_bar_line};
use super::{
    STAFF_HEIGHT, STAFF_SPACE, StaffPosition, fill_circle, pitch_to_staff_position, rgba,
    stroke_line,
};
use crate::core::{AccidentalDisplay, Duration, DurationType, Fraction, Note, Pitch, Step};
use crate::notation::{Clef, KeySignature, TimeSignature};
use crate::stream::{Measure, MusicElement};

/// Distance between the accidentals of a key signature
const KEY_SIGNATURE_SPACING: f32 = STAFF_SPACE * 0.8;

/// A graphical element representing a measure
#[derive(Debug, Clone)]
pub struct MeasureElement {
    /// Width of the measure
    width: f32,
    /// X position
    x: f32,
    /// Y position (staff center)
    staff_y: f32,
    /// Clef for this measure
    clef: Clef,
    /// Time signature (if displayed)
    time_signature: Option<TimeSignature>,
    /// Key signature (if displayed)
    key_signature: Option<KeySignature>,
    /// Measure number
    number: u32,
    /// Whether this is the last measure
    is_last: bool,
    /// Duration, if not that of the drawn measure
    duration: Option<Fraction>,
    /// Space before the first note, such as for signatures
    indent: f32,
    /// Accidentals that are drawn, if not all
    accidentals: Option<Vec<AccidentalDisplay>>,
}

impl MeasureElement {
    /// Create a new measure element
    pub fn new(width: f32, clef: Clef) -> Self {
        Self {
            width,
            x: 0.0,
            staff_y: 0.0,
            clef,
            time_signature: None,
            key_signature: None,
            number: 1,
            is_last: false,
            duration: None,
            indent: 0.0,
            accidentals: None,
        }
    }

    /// Set position
    pub fn set_position(&mut self, x: f32, staff_y: f32) {
        self.x = x;
        self.staff_y = staff_y;
    }

    /// Set time signature
    pub fn set_time_signature(&mut self, ts: TimeSignature) {
        self.time_signature = Some(ts);
    }

    /// Set key signature
    pub fn set_key_signature(&mut self, ks: KeySignature) {
        self.key_signature = Some(ks);
    }

    /// Set measure number
    pub fn set_number(&mut self, number: u32) {
        self.number = number;
    }

    /// Set whether this is the last measure
    pub fn set_last(&mut self, is_last: bool) {
        self.is_last = is_last;
    }

    /// Set the duration of the measure. By default, it is that of the drawn
    /// measure alone, without the time signature of an earlier one.
    pub fn set_duration(&mut self, duration: Fraction) {
        self.duration = Some(duration);
    }

    /// Set the space before the first note, such as for signatures
    pub fn set_indent(&mut self, indent: f32) {
        self.indent = indent;
    }

    /// Set which accidentals are drawn, for all notes in order (see
    /// `Part::make_accidentals`). By default, all altered notes have theirs.
    pub fn set_accidentals(&mut self, accidentals: Vec<AccidentalDisplay>) {
        self.accidentals = Some(accidentals);
    }

    /// Draw the measure from a Measure struct
    pub fn draw_measure(&self, canvas: &mut Canvas, measure: &Measure, config: &RenderConfig) {
        let duration = self.duration.unwrap_or_else(|| measure.duration());
        let mut note_index = 0;

        // Draw each element in the measure
        for (offset, element) in measure.elements() {
            let x = self.offset_to_x(*offset, duration);
            match element {
                MusicElement::Note(note) => {
                    let notes = std::slice::from_ref(note);
                    self.draw_notes(canvas, x, notes, note.duration(), note_index, config);
                    note_index += 1;
                }
                MusicElement::Chord(chord) => {
                    let notes = chord.notes();
                    self.draw_notes(canvas, x, notes, chord.duration(), note_index, config);
                    note_index += notes.len();
                }
                MusicElement::Rest(rest) => self.draw_rest(canvas, x, rest.duration(), config),
            }
        }

        if config.show_bar_numbers {
            canvas.fill_style(rgba(&config.colors.notes));
            canvas.font_size(STAFF_SPACE * 1.2);
            let y = self.staff_y - STAFF_HEIGHT / 2.0 - STAFF_SPACE;
            canvas.fill_text(&measure.measure_number_string(), Point::new(self.x, y));
        }

        // Draw bar line at the end
        let bar_x = self.x + self.width;
        let top_y = self.staff_y - STAFF_HEIGHT / 2.0;
        let bottom_y = self.staff_y + STAFF_HEIGHT / 2.0;
        let colors = &config.colors.bar_lines;
        if self.is_last {
            let widths = (1.0, 3.0, 4.0);
            draw_double_bar_line(canvas, bar_x - 6.0, top_y, bottom_y, widths, colors);
        } else {
            draw_bar_line(canvas, bar_x, top_y, bottom_y, 1.0, colors);
        }
    }

    /// Draw a note or the notes of a chord, of which the first has the given
    /// index in the measure
    fn draw_notes(
        &self,
        canvas: &mut Canvas,
        x: f32,
        notes: &[Note],
        duration: &Duration,
        index: usize,
        config: &RenderConfig,
    ) {
        let positions: Vec<_> = notes
            .iter()
            .map(|note| pitch_to_staff_position(note.pitch(), &self.clef))
            .collect();
        let lowest = positions.iter().map(|p| p.position).min().unwrap_or(0);
        let highest = positions.iter().map(|p| p.position).max().unwrap_or(0);
        // All share one stem, away from the note farthest from the middle.
        let stem_up = lowest as i32 + highest as i32 <= 0;
        let stem_end = if stem_up { highest } else { lowest };

        if config.show_ledger_lines {
            let mut staff = StaffElement::with_config(self.width, config.staff.clone());
            staff.set_position(self.x, self.staff_y);
            let colors = &config.colors.staff_lines;
            for position in [lowest, highest] {
                staff.draw_ledger_lines(canvas, position, x, config.note.head_width, colors);
            }
        }

        for (i, (note, position)) in notes.iter().zip(positions).enumerate() {
            let mut note = note.clone();
            note.set_duration(duration.clone());
            let mut element = NoteElement::new(note, position);
            element.set_position(x, self.staff_y);
            element.set_stem_up(stem_up);
            element.set_show_flags(position.position == stem_end);
            let accidentals = self.accidentals.as_ref();
            if let Some(display) = accidentals.and_then(|list| list.get(index + i)) {
                element.set_show_accidental(display.display_status == Some(true));
            }
            element.draw_to_canvas(canvas, config);
        }
    }

    /// Convert a time offset to X coordinate
    fn offset_to_x(&self, offset: Fraction, duration: Fraction) -> f32 {
        // Space for the first accidental, and up to the bar line
        let start = self.x + self.indent + STAFF_SPACE * 2.0;
        if duration.is_zero() {
            return start;
        }
        let ratio = (offset / duration).to_f32().unwrap_or(0.0);
        start + ratio * (self.width - self.indent - STAFF_SPACE * 2.5)
    }

    /// Draw a rest
    fn draw_rest(&self, canvas: &mut Canvas, x: f32, duration: &Duration, config: &RenderConfig) {
        let colors = &config.colors.rests;
        let color = rgba(colors);
        canvas.stroke_style(color);
        canvas.fill_style(color);
        canvas.line_width(2.0);

        let s = STAFF_SPACE;
        let cy = self.staff_y;

        match duration.type_() {
            Some(DurationType::Whole) => {
                // Whole rest: rectangle hanging from line 4
                let rect = Rect::new(x, cy - s * 0.5 - s * 0.3, x + s * 1.5, cy - s * 0.5);
                canvas.fill_rect(rect);
            }
            Some(DurationType::Half) => {
                // Half rest: rectangle sitting on line 3
                let rect = Rect::new(x, cy, x + s * 1.5, cy + s * 0.3);
                canvas.fill_rect(rect);
            }
            Some(DurationType::Quarter) => {
                // Quarter rest: squiggle shape
                stroke_line(
                    canvas,
                    &[
                        (x + s * 0.3, cy - s),
                        (x, cy - s * 0.5),
                        (x + s * 0.5, cy),
                        (x + s * 0.2, cy + s * 0.5),
                        (x + s * 0.5, cy + s),
                    ],
                );
            }
            Some(DurationType::Eighth) => {
                // Eighth rest: flag with stem
                stroke_line(canvas, &[(x + s * 0.3, cy - s * 0.5), (x, cy + s * 0.5)]);

                // Flag
                fill_circle(canvas, (x + s * 0.3, cy - s * 0.3), s * 0.2);
            }
            Some(DurationType::N16th) | Some(DurationType::N32nd) => {
                // Similar to eighth with more flags
                stroke_line(canvas, &[(x + s * 0.3, cy - s * 0.8), (x, cy + s * 0.8)]);

                // Multiple flags
                let num_flags = match duration.type_() {
                    Some(DurationType::N16th) => 2,
                    Some(DurationType::N32nd) => 3,
                    _ => 1,
                };

                for i in 0..num_flags {
                    let flag_y = cy - s * 0.5 + (i as f32 * s * 0.4);
                    fill_circle(canvas, (x + s * 0.3, flag_y), s * 0.15);
                }
            }
            _ => {
                // Default: draw a simple symbol
                stroke_line(canvas, &[(x, cy - s * 0.5), (x + s * 0.5, cy + s * 0.5)]);
            }
        }

        // Draw dots
        let dots = duration.dots();
        if dots > 0 {
            for i in 0..dots {
                let dot_x = x + s * 2.0 + (i as f32 * s * 0.5);
                fill_circle(canvas, (dot_x, cy), s * 0.1);
            }
        }
    }

    /// Draw time signature
    pub fn draw_time_signature(&self, canvas: &mut Canvas, x: f32, config: &RenderConfig) {
        let Some(ts) = &self.time_signature else {
            return;
        };
        canvas.fill_style(rgba(&config.colors.notes));
        // Digits are two spaces high.
        canvas.font_size(STAFF_SPACE * 2.7);
        let numerator = ts.numerator().to_string();
        let denominator = ts.denominator().to_string();
        let widths = [&numerator, &denominator].map(|text| canvas.text_width(text));
        let center = x + widths[0].max(widths[1]) / 2.0;
        canvas.fill_text(
            &numerator,
            Point::new(center - widths[0] / 2.0, self.staff_y),
        );
        canvas.fill_text(
            &denominator,
            Point::new(center - widths[1] / 2.0, self.staff_y + STAFF_SPACE * 2.0),
        );
    }

    /// Get the width of a key signature
    pub(super) fn key_signature_width(ks: &KeySignature) -> f32 {
        ks.sharps().unsigned_abs().min(7) as f32 * KEY_SIGNATURE_SPACING
    }

    /// Draw key signature
    pub fn draw_key_signature(&self, canvas: &mut Canvas, x: f32, config: &RenderConfig) {
        let Some(ks) = &self.key_signature else {
            return;
        };
        // Staff positions in treble clef, in order F C G D A E B and back
        let (alter, positions): (i8, [i8; 7]) = if ks.sharps() > 0 {
            (1, [4, 1, 5, 2, -1, 3, 0])
        } else {
            (-1, [0, 3, -1, 2, -2, 1, -3])
        };
        // The same steps in other clefs, moved by as little as possible
        let f = Pitch::from_parts(Step::F, Some(4), None);
        let shift = pitch_to_staff_position(&f, &self.clef).position as i32 - 4;
        let shift = (shift + 3).rem_euclid(7) - 3;

        let count = ks.sharps().unsigned_abs().min(7) as usize;
        for (i, &position) in positions.iter().enumerate().take(count) {
            let x = x + i as f32 * KEY_SIGNATURE_SPACING;
            let position = StaffPosition::new(position + shift as i8, alter);
            let y = self.staff_y + position.to_y(STAFF_SPACE);
            draw_accidental(canvas, alter, x, y, &config.colors.accidentals);
        }
    }
}

impl Element for MeasureElement {
    fn limits(&self, _ctx: &BasicContext) -> ViewLimits {
        ViewLimits::fixed(self.width, STAFF_HEIGHT)
    }

    fn draw(&self, _ctx: &Context) {
        // The notes are in the measure that `draw_measure` gets.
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

    #[test]
    fn test_measure_element_creation() {
        let measure = MeasureElement::new(200.0, Clef::treble());
        assert_eq!(measure.width, 200.0);
    }
}
