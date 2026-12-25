//! Beaming logic — grouping consecutive short-duration notes under a beam
//! according to a time signature's beat structure.

use crate::core::{Duration, Fraction};
use crate::notation::TimeSignature;

/// Which part of a beam group a note occupies, for rendering: the first
/// note of a group, one connected on both sides, or the last note.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum BeamType {
    /// The first note of a beam group.
    Start,
    /// A note within a beam group, connected on both sides.
    Continue,
    /// The last note of a beam group.
    Stop,
    /// A short beam to the right, for a note whose neighbors have fewer
    /// beams.
    PartialRight,
    /// A short beam to the left, for a note whose neighbors have fewer
    /// beams.
    PartialLeft,
}

/// One beam group: the indices (into the slice originally passed to
/// `compute_beams`) of the notes it connects, in order.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Beam {
    indices: Vec<usize>,
    /// The beams of each note, from the outermost (eighth note) beam on
    beams: Vec<Vec<BeamType>>,
}

impl Beam {
    /// Connect `notes`: the index, start and number of beams of each
    fn new(notes: &[(usize, Fraction, u32)]) -> Self {
        let has_beam = |i: Option<usize>, level: u32| {
            i.and_then(|i| notes.get(i))
                .is_some_and(|&(_, _, count)| count > level)
        };
        let beam_type = |i: usize, level: u32| match (
            has_beam(i.checked_sub(1), level),
            has_beam(Some(i + 1), level),
        ) {
            (true, true) => BeamType::Continue,
            (true, false) => BeamType::Stop,
            (false, true) => BeamType::Start,
            (false, false) => {
                // Point to the note that completes the next longer value.
                let longer = Fraction::new(1, 1 << level);
                let starts_longer = ((notes[i].1 - notes[0].1) / longer).is_integer();
                if i == 0 || (starts_longer && i + 1 < notes.len()) {
                    BeamType::PartialRight
                } else {
                    BeamType::PartialLeft
                }
            }
        };
        Self {
            indices: notes.iter().map(|&(index, ..)| index).collect(),
            beams: notes
                .iter()
                .enumerate()
                .map(|(i, &(_, _, count))| (0..count).map(|level| beam_type(i, level)).collect())
                .collect(),
        }
    }

    /// The beams of the note at `position` within this group, from the
    /// outermost on: one for an eighth note, two for a 16th note and so on.
    /// Empty if `position` is out of range.
    pub fn beams_at(&self, position: usize) -> &[BeamType] {
        self.beams.get(position).map_or(&[], Vec::as_slice)
    }

    /// The indices (into the original `durations` slice given to
    /// `compute_beams`) of the notes in this beam group.
    pub fn indices(&self) -> &[usize] {
        &self.indices
    }

    /// The outermost beam of the note at `position` within this group (0 =
    /// first note in the group, not a global index into `durations`).
    /// `None` if `position` is out of range.
    pub fn beam_type_at(&self, position: usize) -> Option<BeamType> {
        self.beams_at(position).first().copied()
    }
}

/// The number of beams (or flags) that a note of this duration is written
/// with
fn beam_count(duration: &Duration) -> u32 {
    let length = duration.type_().map_or_else(
        || {
            // A tuplet: 3 notes in the time of 2, 5 or 7 in the time of 4
            let length = duration.quarter_length();
            let notes = length.denom() >> length.denom().trailing_zeros();
            length * Fraction::new(notes, 1 << notes.ilog2())
        },
        |type_| type_.quarter_length(),
    );
    let one = Fraction::new(1, 1);
    if length <= Fraction::new(0, 1) {
        return 0;
    }
    (0..12)
        .find(|&count| length * Fraction::from(1 << count) >= one)
        .unwrap_or(12)
}

/// Group beam-eligible notes (written as eighth notes or shorter) from `durations` — given in order, spanning a single measure
/// starting at offset 0 — into beam groups according to
/// `time_signature`'s beat structure (`TimeSignature::beat_offsets`/
/// `beat_sequence`): consecutive eligible notes are grouped together only
/// while they remain within the same beat. A rest placeholder should be
/// represented by a duration of a quarter note or longer at that
/// position (this function only sees durations, not rests/notes, so the
/// caller is responsible for that substitution) — it, or crossing into
/// the next beat, breaks the current group. A single eligible note with
/// no beam-mate on either side is not returned as its own group (nothing
/// to beam it to). Shorter notes get secondary beams (see
/// `Beam::beams_at`). Mirrors music21's `makeBeams`.
pub fn compute_beams(durations: &[Duration], time_signature: &TimeSignature) -> Vec<Beam> {
    let beat_starts = time_signature.beat_offsets();
    let beat_lengths = time_signature.beat_sequence();

    let beat_index_for = |offset: Fraction| -> usize {
        for (i, (&start, &length)) in beat_starts.iter().zip(beat_lengths.iter()).enumerate() {
            if offset >= start && offset < start + length {
                return i;
            }
        }
        beat_starts.len().saturating_sub(1)
    };

    let mut groups: Vec<Beam> = Vec::new();
    let mut current: Vec<(usize, Fraction, u32)> = Vec::new();
    let mut current_beat = 0;
    let mut offset = Fraction::new(0, 1);
    let mut finish = |current: &mut Vec<_>| {
        if current.len() > 1 {
            groups.push(Beam::new(current));
        }
        current.clear();
    };

    for (i, duration) in durations.iter().enumerate() {
        let length = duration.quarter_length();
        let count = if length > Fraction::new(0, 1) {
            beam_count(duration)
        } else {
            0
        };
        let beat = beat_index_for(offset);
        if count == 0 || beat != current_beat {
            finish(&mut current);
        }
        if count > 0 {
            current.push((i, offset, count));
            current_beat = beat;
        }
        offset += length;
    }
    finish(&mut current);

    groups
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_compute_beams_groups_within_a_beat_in_common_time() {
        // 4/4: 8 eighth notes, one beat = 1 quarter length = 2 eighths.
        // Expect 4 separate beam groups of 2 notes each.
        let durations: Vec<Duration> = (0..8).map(|_| Duration::eighth()).collect();
        let beams = compute_beams(&durations, &TimeSignature::common_time());

        assert_eq!(beams.len(), 4);
        for (i, beam) in beams.iter().enumerate() {
            assert_eq!(beam.indices(), &[i * 2, i * 2 + 1]);
            assert_eq!(beam.beam_type_at(0), Some(BeamType::Start));
            assert_eq!(beam.beam_type_at(1), Some(BeamType::Stop));
        }
    }

    #[test]
    fn test_compute_beams_quarter_notes_break_grouping() {
        // Eighth+eighth (beat 1), quarter (beat 2), eighth+eighth (beat
        // 3): the intervening quarter note must prevent the two eighth
        // pairs from being merged into one beam group.
        let durations = vec![
            Duration::eighth(),
            Duration::eighth(),
            Duration::quarter(),
            Duration::eighth(),
            Duration::eighth(),
        ];
        let beams = compute_beams(&durations, &TimeSignature::common_time());
        assert_eq!(beams.len(), 2);
        assert_eq!(beams[0].indices(), &[0, 1]);
        assert_eq!(beams[1].indices(), &[3, 4]);
    }

    #[test]
    fn test_compute_beams_compound_meter_groups_whole_beat() {
        // 6/8: each beat is a full dotted quarter (3 eighth notes). Six
        // eighth notes should beam as two groups of 3, not three groups
        // of 2 (which a naive "pair eighths" rule would produce).
        let durations: Vec<Duration> = (0..6).map(|_| Duration::eighth()).collect();
        let beams = compute_beams(&durations, &TimeSignature::six_eight());

        assert_eq!(beams.len(), 2);
        assert_eq!(beams[0].indices(), &[0, 1, 2]);
        assert_eq!(beams[1].indices(), &[3, 4, 5]);
    }

    #[test]
    fn test_compute_beams_does_not_cross_beat_boundary() {
        // 3/4: three quarter-note beats. Splitting each into two eighths
        // must never let a beam span across a beat boundary.
        let durations: Vec<Duration> = (0..6).map(|_| Duration::eighth()).collect();
        let beams = compute_beams(&durations, &TimeSignature::three_four());

        assert_eq!(beams.len(), 3);
        assert_eq!(beams[0].indices(), &[0, 1]);
        assert_eq!(beams[1].indices(), &[2, 3]);
        assert_eq!(beams[2].indices(), &[4, 5]);
    }

    #[test]
    fn test_secondary_beams() {
        use BeamType::*;

        let beams = |lengths: &[(i64, i64)]| -> Vec<Vec<BeamType>> {
            let durations: Vec<Duration> = lengths
                .iter()
                .map(|&(n, d)| Duration::from_quarter_length(Fraction::new(n, d)))
                .collect();
            let groups = compute_beams(&durations, &TimeSignature::six_eight());
            assert_eq!(groups.len(), 1);
            (0..lengths.len())
                .map(|i| groups[0].beams_at(i).to_vec())
                .collect()
        };
        // Eighth, two 16ths, eighth
        assert_eq!(
            beams(&[(1, 2), (1, 4), (1, 4), (1, 2)]),
            [
                vec![Start],
                vec![Continue, Start],
                vec![Continue, Stop],
                vec![Stop]
            ]
        );
        // Dotted eighth, 16th, eighth
        assert_eq!(
            beams(&[(3, 4), (1, 4), (1, 2)]),
            [vec![Start], vec![Continue, PartialLeft], vec![Stop]]
        );
        // 16th, dotted eighth, eighth
        assert_eq!(
            beams(&[(1, 4), (3, 4), (1, 2)]),
            [vec![Start, PartialRight], vec![Continue], vec![Stop]]
        );
    }

    #[test]
    fn test_triplet_quarters_have_no_beam() {
        let third = Duration::from_quarter_length(Fraction::new(2, 3));
        assert_eq!(beam_count(&third), 0);
        let eighth = Duration::from_quarter_length(Fraction::new(1, 3));
        assert_eq!(beam_count(&eighth), 1);
        assert_eq!(beam_count(&Duration::sixteenth()), 2);
    }
}
