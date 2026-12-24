//! Score element - the top-level rendering element

use std::any::Any;

use mkgraphic::prelude::*;
use mkgraphic::support::canvas::Canvas;

use super::clef::ClefElement;
use super::config::RenderConfig;
use super::measure::MeasureElement;
use super::staff::{StaffElement, draw_bar_line};
use super::{STAFF_HEIGHT, STAFF_SPACE, rgba};
use crate::stream::{Part, Score};

/// A graphical element representing an entire score
#[derive(Debug, Clone)]
pub struct ScoreElement {
    /// The parts, with the signatures of the score in the first measure
    parts: Vec<Part>,
    /// Rendering configuration
    config: RenderConfig,
    /// Total width
    width: f32,
    /// Total height
    height: f32,
}

impl ScoreElement {
    /// Create a new score element from a Score
    pub fn new(score: &Score, config: RenderConfig) -> Self {
        let mut parts = score.parts().to_vec();
        for part in &mut parts {
            let Some(measure) = part.measure_mut(0) else {
                continue;
            };
            if let Some(ts) = score
                .time_signature()
                .filter(|_| measure.time_signature().is_none())
            {
                measure.set_time_signature(*ts);
            }
            if let Some(ks) = score
                .key_signature()
                .filter(|_| measure.key_signature().is_none())
            {
                measure.set_key_signature(*ks);
            }
        }

        let measures = parts.iter().map(Part::num_measures).max().unwrap_or(0);
        let width = measures_x(&parts, &config)
            + measures.max(1) as f32 * config.measure_width
            + config.margin_right;
        let height = config.margin_top
            + parts.len().max(1) as f32 * (config.staff.height + config.staff_spacing)
            + config.margin_bottom;

        Self {
            parts,
            config,
            width,
            height,
        }
    }

    /// Get the width
    pub fn width(&self) -> f32 {
        self.width
    }

    /// Get the height
    pub fn height(&self) -> f32 {
        self.height
    }

    /// Draw the score to a canvas
    pub fn draw_to_canvas(&self, canvas: &mut Canvas, config: &RenderConfig) {
        // Clear background
        canvas.clear(rgba(&config.colors.background));
        self.draw_parts(canvas, config);
    }

    /// Draw all parts
    fn draw_parts(&self, canvas: &mut Canvas, config: &RenderConfig) {
        let staff_with_spacing = config.staff.height + config.staff_spacing;
        for (i, part) in self.parts.iter().enumerate() {
            let staff_y = config.margin_top + STAFF_HEIGHT / 2.0 + i as f32 * staff_with_spacing;
            self.draw_part(canvas, part, staff_y, config);
        }
    }

    /// Draw a part with the center of its staff at the given Y position
    fn draw_part(&self, canvas: &mut Canvas, part: &Part, staff_y: f32, config: &RenderConfig) {
        // Draw staff lines
        let staff_width = self.width - config.margin_left - config.margin_right;
        let mut staff = StaffElement::with_config(staff_width, config.staff.clone());
        staff.set_position(config.margin_left, staff_y);
        staff.draw_to_canvas(canvas, &config.colors.staff_lines);

        // Draw clef
        let clef = part.clef_at(0).copied().unwrap_or_default();
        let mut clef_element = ClefElement::new(clef);
        clef_element.set_position(config.margin_left + 5.0, staff_y);
        clef_element.draw_to_canvas(canvas, config);

        // Draw initial bar line
        let start_x = measures_x(&self.parts, config);
        let top_y = staff_y - STAFF_HEIGHT / 2.0;
        let bottom_y = staff_y + STAFF_HEIGHT / 2.0;
        let bar_colors = &config.colors.bar_lines;
        draw_bar_line(canvas, start_x, top_y, bottom_y, 1.0, bar_colors);

        // Draw measures
        for (i, measure) in part.measures().iter().enumerate() {
            let x = start_x + i as f32 * config.measure_width;
            let clef = part.clef_at(i).copied().unwrap_or_default();
            let mut element = MeasureElement::new(config.measure_width, clef);
            element.set_position(x, staff_y);
            element.set_number(measure.number());
            element.set_last(i + 1 == part.num_measures());
            element.set_duration(part.measure_duration(i));
            element.set_accidentals(part.make_accidentals(i));

            // Signatures are before the first measure, or at the start of
            // others that change them.
            let mut signature_x = if i == 0 {
                config.margin_left + config.clef_width
            } else {
                x + STAFF_SPACE
            };
            if i > 0 && measure.clef().is_some() {
                let mut clef_element = ClefElement::new(clef);
                clef_element.set_position(signature_x, staff_y);
                clef_element.set_scale(0.75);
                clef_element.draw_to_canvas(canvas, config);
                signature_x += clef_element.width() + STAFF_SPACE;
            }
            if let Some(ks) = measure.key_signature() {
                element.set_key_signature(*ks);
                element.draw_key_signature(canvas, signature_x, config);
                signature_x += MeasureElement::key_signature_width(ks) + STAFF_SPACE;
            }
            if let Some(ts) = measure.time_signature() {
                element.set_time_signature(*ts);
                element.draw_time_signature(canvas, signature_x, config);
                signature_x += config.time_sig_width;
            }
            if i > 0 {
                element.set_indent(signature_x - x - STAFF_SPACE);
            }
            element.draw_measure(canvas, measure, config);
        }
    }
}

/// Get the X position of the first measure, after the clef and signatures
fn measures_x(parts: &[Part], config: &RenderConfig) -> f32 {
    let key_width = parts
        .iter()
        .filter_map(|part| part.key_signature_at(0))
        .map(|ks| MeasureElement::key_signature_width(ks) + STAFF_SPACE)
        .fold(config.key_sig_width, f32::max);
    config.margin_left + config.clef_width + key_width + config.time_sig_width
}

impl Element for ScoreElement {
    fn limits(&self, _ctx: &BasicContext) -> ViewLimits {
        ViewLimits::fixed(self.width, self.height)
    }

    fn draw(&self, ctx: &Context) {
        let canvas = &mut *ctx.canvas.borrow_mut();
        canvas.save();
        canvas.clip(ctx.bounds);
        canvas.fill_style(rgba(&self.config.colors.background));
        canvas.fill_rect(ctx.bounds);
        canvas.translate(Point::new(ctx.bounds.left, ctx.bounds.top));
        self.draw_parts(canvas, &self.config);
        canvas.restore();
    }

    fn as_any(&self) -> &dyn Any {
        self
    }

    fn as_any_mut(&mut self) -> &mut dyn Any {
        self
    }
}

/// Helper to create a canvas and render a score
pub fn render_score_to_image(score: &Score, config: &RenderConfig) -> Option<Vec<u8>> {
    let element = ScoreElement::new(score, config.clone());
    let width = (element.width() * config.scale) as u32;
    let height = (element.height() * config.scale) as u32;

    let mut canvas = Canvas::new(width, height)?;

    if config.scale != 1.0 {
        canvas.scale(config.scale, config.scale);
    }

    element.draw_to_canvas(&mut canvas, config);

    // Return PNG data
    canvas.pixmap().encode_png().ok()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_score_element_creation() {
        let score = Score::new();
        let config = RenderConfig::default();
        let element = ScoreElement::new(&score, config);

        assert!(element.width() > 0.0);
        assert!(element.height() > 0.0);
    }

    /// Number of dark pixels in the given columns
    fn ink(canvas: &Canvas, columns: std::ops::Range<u32>) -> usize {
        let pixmap = canvas.pixmap();
        (0..pixmap.height())
            .flat_map(|y| columns.clone().map(move |x| (x, y)))
            .filter(|&(x, y)| pixmap.pixel(x, y).is_some_and(|pixel| pixel.red() < 128))
            .count()
    }

    #[test]
    fn test_chords_rests_and_signatures_are_drawn() {
        use crate::core::{Chord, Duration, Pitch, Rest};
        use crate::notation::{KeySignature, TimeSignature};
        use crate::stream::{Measure, MusicElement};

        let config = RenderConfig::default();
        let draw = |elements: Vec<MusicElement>, signatures: bool| {
            let mut measure = Measure::new(1);
            for element in elements {
                measure.append(element);
            }
            let mut part = Part::new();
            part.add_measure(measure);
            let mut score = Score::new();
            score.add_part(part);
            if signatures {
                score.set_key_signature(KeySignature::new(1, false));
                score.set_time_signature(TimeSignature::new(12, 8));
            }
            let element = ScoreElement::new(&score, config.clone());
            let mut canvas = Canvas::new(element.width() as u32, element.height() as u32).unwrap();
            element.draw_to_canvas(&mut canvas, &config);
            canvas
        };
        let start = (config.margin_left + config.clef_width) as u32;
        let measure = measures_x(&[], &config) as u32;

        let empty = draw(Vec::new(), false);
        let end = empty.width();
        let chord = Chord::major_triad(Pitch::new("C4").unwrap());
        for element in [
            MusicElement::Chord(chord),
            MusicElement::Rest(Rest::new(Duration::quarter())),
        ] {
            let canvas = draw(vec![element], false);
            assert!(ink(&canvas, measure..end) > ink(&empty, measure..end));
        }
        let signatures = draw(Vec::new(), true);
        assert!(ink(&signatures, start..measure) > ink(&empty, start..measure));
    }
}
