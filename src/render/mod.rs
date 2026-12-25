//! Score rendering module
//!
//! This module provides graphical rendering of musical scores using mkgraphic.
//!
//! # Components
//!
//! - [`ScoreRenderer`] - Main renderer for full scores
//! - [`StaffElement`] - Element for rendering a single staff
//! - [`NoteElement`] - Element for rendering notes
//! - [`ClefElement`] - Element for rendering clefs

mod clef;
mod config;
mod elements;
mod measure;
mod note;
mod staff;

pub use clef::ClefElement;
pub use config::{ColorScheme, NoteConfig, RenderConfig, StaffConfig};
pub use elements::{ScoreElement, render_score_to_image};
pub use measure::MeasureElement;
pub use note::NoteElement;
pub use staff::StaffElement;

use mkgraphic::support::canvas::Canvas;
use mkgraphic::support::circle::Circle;
use mkgraphic::support::color::Color;
use mkgraphic::support::point::Point;

use crate::core::Pitch;
use crate::notation::Clef;
use crate::stream::Score;

/// Staff line spacing constant (in points)
pub const STAFF_SPACE: f32 = 8.0;

/// Default staff height (5 lines = 4 spaces)
pub const STAFF_HEIGHT: f32 = STAFF_SPACE * 4.0;

/// Ledger line extension beyond notehead
pub const LEDGER_EXTENSION: f32 = 4.0;

/// Note positions relative to staff
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct StaffPosition {
    /// Line/space position (0 = middle line, positive = up)
    pub position: i8,
    /// Accidental offset in semitones
    pub accidental: i8,
}

impl StaffPosition {
    /// Create a new staff position
    pub fn new(position: i8, accidental: i8) -> Self {
        Self {
            position,
            accidental,
        }
    }

    /// Convert to Y coordinate relative to staff center
    pub fn to_y(&self, staff_space: f32) -> f32 {
        -(self.position as f32) * (staff_space / 2.0)
    }
}

/// Score renderer that creates mkgraphic elements from a Score
pub struct ScoreRenderer {
    config: RenderConfig,
}

impl ScoreRenderer {
    /// Create a new score renderer with default configuration
    pub fn new() -> Self {
        Self {
            config: RenderConfig::default(),
        }
    }

    /// Create a new score renderer with custom configuration
    pub fn with_config(config: RenderConfig) -> Self {
        Self { config }
    }

    /// Get the configuration
    pub fn config(&self) -> &RenderConfig {
        &self.config
    }

    /// Get mutable configuration
    pub fn config_mut(&mut self) -> &mut RenderConfig {
        &mut self.config
    }

    /// Render a score to a ScoreElement
    pub fn render(&self, score: &Score) -> ScoreElement {
        ScoreElement::new(score, self.config.clone())
    }

    /// Render a score directly to a canvas
    pub fn render_to_canvas(&self, score: &Score, canvas: &mut Canvas) {
        let element = self.render(score);
        element.draw_to_canvas(canvas, &self.config);
    }

    /// Calculate the required canvas size for a score
    pub fn calculate_size(&self, score: &Score) -> (u32, u32) {
        let element = self.render(score);
        (element.width() as u32, element.height() as u32)
    }
}

impl Default for ScoreRenderer {
    fn default() -> Self {
        Self::new()
    }
}

/// Convert MIDI note number to staff position for a given clef. The note is
/// spelled as in [`Pitch::from_midi`].
pub fn midi_to_staff_position(midi: u8, clef: &Clef) -> StaffPosition {
    pitch_to_staff_position(&Pitch::from_midi(midi), clef)
}

/// Convert a pitch to its staff position for a given clef
pub fn pitch_to_staff_position(pitch: &Pitch, clef: &Clef) -> StaffPosition {
    // Staff position convention:
    // - Position 0 = middle line of staff (line 3)
    // - Position 4 = top line
    // - Position -4 = bottom line
    // - Each line/space increments by 1
    //
    // In treble clef:
    // - G4 (67) on line 2 = position -2
    // - Middle C (60) is on first ledger line below = position -6
    //
    // In bass clef:
    // - F3 (53) on line 4 = position 2
    let reference = Pitch::from_midi(clef.reference_pitch()).diatonic_note_num();
    let reference_position = (clef.line() as i32 - 3) * 2;
    let position = reference_position + pitch.diatonic_note_num() - reference;
    StaffPosition::new(
        position.clamp(i8::MIN.into(), i8::MAX.into()) as i8,
        pitch.alter().round() as i8,
    )
}

/// Convert a color of the configuration
fn rgba(color: &(f32, f32, f32, f32)) -> Color {
    Color::new(color.0, color.1, color.2, color.3)
}

/// Draw connected lines
fn stroke_line(canvas: &mut Canvas, points: &[(f32, f32)]) {
    canvas.begin_path();
    for (i, &(x, y)) in points.iter().enumerate() {
        if i == 0 {
            canvas.move_to(Point::new(x, y));
        } else {
            canvas.line_to(Point::new(x, y));
        }
    }
    canvas.stroke();
}

/// Draw a filled circle
fn fill_circle(canvas: &mut Canvas, center: (f32, f32), radius: f32) {
    canvas.begin_path();
    canvas.add_circle(Circle::new(Point::new(center.0, center.1), radius));
    canvas.fill();
}

/// Draw the outline of a circle
fn stroke_circle(canvas: &mut Canvas, center: (f32, f32), radius: f32) {
    canvas.begin_path();
    canvas.add_circle(Circle::new(Point::new(center.0, center.1), radius));
    canvas.stroke();
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_staff_position_to_y() {
        let pos = StaffPosition::new(0, 0);
        assert_eq!(pos.to_y(STAFF_SPACE), 0.0);

        let pos = StaffPosition::new(2, 0);
        assert_eq!(pos.to_y(STAFF_SPACE), -STAFF_SPACE);

        let pos = StaffPosition::new(-2, 0);
        assert_eq!(pos.to_y(STAFF_SPACE), STAFF_SPACE);
    }

    #[test]
    fn test_midi_to_staff_position() {
        let treble = Clef::treble();

        // Middle C in treble clef should be below the staff
        let pos = midi_to_staff_position(60, &treble);
        assert!(pos.position < -4); // Below bottom line
    }

    #[test]
    fn test_staff_positions_follow_the_spelling() {
        let position = |name: &str, clef: Clef| {
            let position = pitch_to_staff_position(&Pitch::new(name).unwrap(), &clef);
            (position.position, position.accidental)
        };
        assert_eq!(position("G4", Clef::treble()), (-2, 0));
        assert_eq!(position("C4", Clef::treble()), (-6, 0));
        assert_eq!(position("F5", Clef::treble()), (4, 0));
        assert_eq!(position("F#5", Clef::treble()), (4, 1));
        assert_eq!(position("Gb5", Clef::treble()), (5, -1));
        assert_eq!(position("F3", Clef::bass()), (2, 0));
        assert_eq!(position("G2", Clef::bass()), (-4, 0));
        assert_eq!(position("C4", Clef::alto()), (0, 0));
    }
}
