//! Score to MIDI conversion and vice versa

use std::collections::HashMap;

use super::file::MidiFile;
use super::message::{MetaEvent, MidiMessage};
use super::track::MidiTrack;
use super::{GM_INSTRUMENTS, MidiFormat};

use crate::core::{Duration, Fraction, Note, Pitch, TieType};
use crate::notation::{KeySignature, Tempo, TimeSignature};
use crate::stream::{Instrument, Measure, MusicElement, Part, Score};

/// A note with its start and end tick
struct TimedNote {
    start: u64,
    end: u64,
    key: u8,
    velocity: u8,
}

/// Conversion from Score to MIDI
pub struct ScoreToMidi {
    /// Ticks per quarter note
    ticks_per_quarter: u16,
}

impl ScoreToMidi {
    /// Create a new converter
    pub fn new() -> Self {
        Self {
            ticks_per_quarter: 480,
        }
    }

    /// Set ticks per quarter note
    pub fn with_ticks_per_quarter(mut self, tpq: u16) -> Self {
        self.ticks_per_quarter = tpq;
        self
    }

    /// Convert a Score to a MidiFile
    pub fn convert(&self, score: &Score) -> MidiFile {
        let mut midi = MidiFile::with_format(MidiFormat::MultiTrack, self.ticks_per_quarter);

        // Create tempo track
        let tempo_track = midi.add_track();
        tempo_track.set_name("Tempo");

        // Add initial tempo if specified
        if let Some(tempo) = score.tempo() {
            tempo_track.add_tempo(0, tempo.bpm());
        } else {
            tempo_track.add_tempo(0, 120.0);
        }

        self.add_signatures(score, tempo_track);
        tempo_track.add_end_of_track();

        // Convert each part to a track
        for (i, part) in score.parts().iter().enumerate() {
            let track = midi.add_track();
            track.set_name(part.name().unwrap_or(&format!("Part {}", i + 1)));

            // All channels in turn, except the one for percussion
            let mut channel = (i % 15) as u8;
            if channel >= 9 {
                channel += 1;
            }

            // Set initial program if specified
            if let Some(instrument) = part.instrument() {
                channel = instrument.midi_channel().unwrap_or(channel);
                track.add_program_change(0, channel, instrument.midi_program());
            }

            let time_signature = score.time_signature();
            for note in self.convert_part(part, time_signature) {
                let duration = note.end - note.start;
                track.add_note(note.start, duration, channel, note.key, note.velocity);
            }
            track.add_end_of_track();
        }

        midi.link_note_events();
        midi
    }

    /// Add the time and key signatures of the score, and of the measures of
    /// its first part
    fn add_signatures(&self, score: &Score, track: &mut MidiTrack) {
        let mut time_signature = score.time_signature().copied();
        let mut key_signature = score.key_signature().copied();
        let mut previous = (None, None);
        let mut offset = Fraction::from(0);
        let part = score.parts().first();
        for index in 0..part.map_or(1, |part| part.num_measures().max(1)) {
            if let Some(measure) = part.and_then(|part| part.measure(index)) {
                time_signature = measure.time_signature().copied().or(time_signature);
                key_signature = measure.key_signature().copied().or(key_signature);
            }
            let tick = self.fraction_to_ticks(offset);
            if let Some(ts) = time_signature.filter(|_| time_signature != previous.0) {
                track.add_time_signature(tick, ts.numerator(), ts.denominator());
            }
            if let Some(ks) = key_signature.filter(|_| key_signature != previous.1) {
                track.add_key_signature(tick, ks.sharps(), ks.is_minor());
            }
            previous = (time_signature, key_signature);
            if let Some(part) = part {
                offset += measure_duration(part, index, score.time_signature());
            }
        }
    }

    /// Get the notes of a Part. Tied notes become one.
    fn convert_part(&self, part: &Part, time_signature: Option<&TimeSignature>) -> Vec<TimedNote> {
        let mut notes: Vec<TimedNote> = Vec::new();
        // Index of the note of each key that a tie leads on from
        let mut tied: HashMap<u8, usize> = HashMap::new();
        let mut measure_start = Fraction::from(0);

        for (index, measure) in part.measures().iter().enumerate() {
            for (offset, element) in measure.elements() {
                let start = measure_start + *offset;
                let end = self.fraction_to_ticks(start + element.quarter_length());
                let start = self.fraction_to_ticks(start);
                let element_notes = match element {
                    MusicElement::Note(note) => std::slice::from_ref(note),
                    MusicElement::Chord(chord) => chord.notes(),
                    // Rests don't produce MIDI events
                    MusicElement::Rest(_) => continue,
                };
                for note in element_notes {
                    let key = note.midi();
                    let tie = note.tie().map(|tie| tie.type_);
                    let previous = tied.remove(&key).filter(|&previous| {
                        matches!(tie, Some(TieType::Continue | TieType::Stop))
                            && notes[previous].end == start
                    });
                    let current = if let Some(previous) = previous {
                        notes[previous].end = end;
                        previous
                    } else {
                        notes.push(TimedNote {
                            start,
                            end,
                            key,
                            velocity: note.volume().velocity,
                        });
                        notes.len() - 1
                    };
                    if matches!(tie, Some(TieType::Start | TieType::Continue)) {
                        tied.insert(key, current);
                    }
                }
            }
            measure_start += measure_duration(part, index, time_signature);
        }
        notes
    }

    /// Convert a fraction (quarter lengths) to ticks
    fn fraction_to_ticks(&self, fraction: Fraction) -> u64 {
        let ticks = fraction * Fraction::from(self.ticks_per_quarter as i64);
        ticks.round().to_integer().max(0) as u64
    }
}

/// Get the duration of a measure of a part of a score with the given time
/// signature, which applies until the part has one.
fn measure_duration(part: &Part, index: usize, score: Option<&TimeSignature>) -> Fraction {
    match score {
        Some(ts)
            if part.time_signature_at(index).is_none()
                && part
                    .measure(index)
                    .is_some_and(|measure| measure.explicit_duration().is_none()) =>
        {
            ts.bar_duration()
        }
        _ => part.measure_duration(index),
    }
}

impl Default for ScoreToMidi {
    fn default() -> Self {
        Self::new()
    }
}

/// Conversion from MIDI to Score
pub struct MidiToScore {
    /// Quantization grid (in ticks)
    quantize_ticks: Option<u64>,
    /// Whether to separate voices
    separate_voices: bool,
}

impl MidiToScore {
    /// Create a new converter
    pub fn new() -> Self {
        Self {
            quantize_ticks: None,
            separate_voices: false,
        }
    }

    /// Set quantization. Notes start and end at multiples of the given ticks,
    /// and are at least that long.
    pub fn with_quantization(mut self, ticks: u64) -> Self {
        self.quantize_ticks = Some(ticks).filter(|&ticks| ticks > 0);
        self
    }

    /// Enable voice separation. Notes of a track that overlap then become
    /// several parts, each with one note at a time.
    pub fn with_voice_separation(mut self, enabled: bool) -> Self {
        self.separate_voices = enabled;
        self
    }

    /// Convert a MidiFile to a Score
    pub fn convert(&self, midi: &MidiFile) -> Score {
        let mut score = Score::new();
        let signatures = Signatures::new(midi);
        if let Some(tempo) = signatures.tempo {
            score.set_tempo(Tempo::new(tempo));
        }
        if let Some((_, time_signature)) = signatures.time.first() {
            score.set_time_signature(*time_signature);
        }
        if let Some((_, key_signature)) = signatures.key.first() {
            score.set_key_signature(*key_signature);
        }

        for (index, track) in midi.tracks().iter().enumerate() {
            // The first of several tracks often has only the tempo.
            let is_tempo_track = index == 0
                && midi.num_tracks() > 1
                && midi.format() == MidiFormat::MultiTrack
                && track.note_events().next().is_none();
            if !is_tempo_track {
                self.convert_track(track, midi.ticks_per_quarter(), &signatures, &mut score);
            }
        }

        score
    }

    /// Convert a MidiTrack to a Part, or to one for each of its voices
    fn convert_track(
        &self,
        track: &MidiTrack,
        ticks_per_quarter: u16,
        signatures: &Signatures,
        score: &mut Score,
    ) {
        let notes = self.notes(track);
        let mut voices: Vec<Vec<TimedNote>> = vec![Vec::new()];
        if self.separate_voices {
            for note in notes {
                let free = voices
                    .iter_mut()
                    .find(|voice| voice.last().is_none_or(|last| last.end <= note.start));
                match free {
                    Some(voice) => voice.push(note),
                    None => voices.push(vec![note]),
                }
            }
        } else {
            voices[0] = notes;
        }

        let channel = track.events().iter().find_map(|event| event.channel());
        let program = track
            .events()
            .iter()
            .find_map(|event| match event.message() {
                MidiMessage::ProgramChange { program, .. } => Some(*program),
                _ => None,
            });
        let instrument = program.map(|program| {
            let mut instrument = Instrument::new(GM_INSTRUMENTS[program as usize & 0x7F], program);
            if let Some(channel) = channel {
                instrument.set_midi_channel(channel);
            }
            instrument
        });

        for voice in voices {
            let mut part = Part::new();
            if let Some(name) = track.name() {
                part.set_name(name);
            }
            if let Some(instrument) = &instrument {
                part.set_instrument(instrument.clone());
            }
            add_measures(&mut part, &voice, ticks_per_quarter, signatures);
            score.add_part(part);
        }
    }

    /// Get the notes of a track in order of their start
    fn notes(&self, track: &MidiTrack) -> Vec<TimedNote> {
        // The notes of a file that was just read are not linked yet.
        let mut track = track.clone();
        track.make_absolute_times();
        track.link_note_events();

        let quantize = |tick: u64| match self.quantize_ticks {
            Some(grid) => (tick + grid / 2) / grid * grid,
            None => tick,
        };
        let shortest = self.quantize_ticks.unwrap_or(0);
        let mut notes: Vec<_> = track
            .note_events()
            .filter_map(|event| {
                let start = quantize(event.tick());
                let end = quantize(event.tick() + event.tick_duration(track.events())?);
                Some(TimedNote {
                    start,
                    end: end.max(start + shortest),
                    key: event.key()?,
                    velocity: event.velocity()?,
                })
            })
            .collect();
        notes.sort_by_key(|note| note.start);
        notes
    }
}

/// Tempo and signatures from all tracks of a file
struct Signatures {
    /// First tempo in BPM
    tempo: Option<f64>,
    /// Time signatures with their ticks, in order
    time: Vec<(u64, TimeSignature)>,
    /// Key signatures with their ticks, in order
    key: Vec<(u64, KeySignature)>,
}

impl Signatures {
    fn new(midi: &MidiFile) -> Self {
        let mut tempo: Vec<(u64, f64)> = Vec::new();
        let (mut time, mut key) = (Vec::new(), Vec::new());
        for (tick, event) in midi.tracks().iter().flat_map(MidiTrack::absolute_events) {
            let MidiMessage::Meta(meta) = event.message() else {
                continue;
            };
            match meta {
                MetaEvent::Tempo(us) if *us > 0 => tempo.push((tick, 60_000_000.0 / *us as f64)),
                MetaEvent::TimeSignature { numerator, .. } if *numerator > 0 => {
                    if let Some(denominator) = meta.time_signature_denominator() {
                        time.push((tick, TimeSignature::new(*numerator, denominator)));
                    }
                }
                MetaEvent::KeySignature {
                    sharps_flats,
                    minor,
                } => key.push((tick, KeySignature::new(*sharps_flats, *minor))),
                _ => {}
            }
        }
        time.sort_by_key(|&(tick, _)| tick);
        key.sort_by_key(|&(tick, _)| tick);
        Self {
            tempo: tempo
                .into_iter()
                .min_by_key(|&(tick, _)| tick)
                .map(|(_, bpm)| bpm),
            time,
            key,
        }
    }
}

/// Get the last signature until the given tick
fn signature_at<T>(signatures: &[(u64, T)], tick: u64) -> Option<&T> {
    let index = signatures.partition_point(|&(start, _)| start <= tick);
    Some(&signatures[index.checked_sub(1)?].1)
}

/// Add measures with the given notes to a part. Signatures that change within
/// a measure apply from the next one.
fn add_measures(
    part: &mut Part,
    notes: &[TimedNote],
    ticks_per_quarter: u16,
    signatures: &Signatures,
) {
    let ticks_per_quarter = ticks_per_quarter.max(1) as i64;
    let quarters = |ticks: u64| Fraction::new(ticks as i64, ticks_per_quarter);

    let mut notes = notes.iter().peekable();
    let mut start: u64 = 0;
    let (mut time_signature, mut key_signature) = (None, None);
    for number in 1.. {
        let mut measure = Measure::new(number);
        let time = signature_at(&signatures.time, start);
        if let Some(time) = time.filter(|_| time != time_signature) {
            measure.set_time_signature(*time);
        }
        let key = signature_at(&signatures.key, start);
        if let Some(key) = key.filter(|_| key != key_signature) {
            measure.set_key_signature(*key);
        }
        (time_signature, key_signature) = (time, key);

        let bar = time.map_or(Fraction::from(4), TimeSignature::bar_duration);
        let ticks = (bar * Fraction::from(ticks_per_quarter)).round();
        let end = start + ticks.to_integer().max(1) as u64;
        while let Some(note) = notes.next_if(|note| note.start < end) {
            let duration = Duration::from_quarter_length(quarters(note.end - note.start));
            let mut element = Note::new(Pitch::from_midi(note.key), duration);
            element.set_velocity(note.velocity);
            measure.insert(quarters(note.start - start), MusicElement::Note(element));
        }
        part.add_measure(measure);
        if notes.peek().is_none() {
            break;
        }
        start = end;
    }
}

impl Default for MidiToScore {
    fn default() -> Self {
        Self::new()
    }
}

// Implement From traits for convenience

impl From<&MidiFile> for Score {
    fn from(midi: &MidiFile) -> Score {
        MidiToScore::new().convert(midi)
    }
}

impl From<&Score> for MidiFile {
    fn from(score: &Score) -> MidiFile {
        ScoreToMidi::new().convert(score)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::core::{Step, Tie};
    use crate::midi::MidiEvent;

    #[test]
    fn test_score_to_midi() {
        let mut score = Score::new();
        let mut part = Part::new();
        part.set_name("Piano");

        let mut measure = Measure::new(1);
        let note = Note::new(
            Pitch::from_parts(Step::C, Some(4), None),
            Duration::quarter(),
        );
        measure.append(MusicElement::Note(note));
        part.add_measure(measure);

        score.add_part(part);

        let midi = ScoreToMidi::new().convert(&score);

        assert_eq!(midi.num_tracks(), 2); // Tempo + Piano
        assert_eq!(midi.track(1).unwrap().name(), Some("Piano"));
    }

    #[test]
    fn test_fraction_to_ticks() {
        let converter = ScoreToMidi::new().with_ticks_per_quarter(480);

        // Quarter note = 480 ticks
        assert_eq!(converter.fraction_to_ticks(Fraction::new(1, 1)), 480);

        // Half note = 960 ticks
        assert_eq!(converter.fraction_to_ticks(Fraction::new(2, 1)), 960);

        // Eighth note = 240 ticks
        assert_eq!(converter.fraction_to_ticks(Fraction::new(1, 2)), 240);
    }

    /// Returns (measure index, offset, length, key) of the notes of a part.
    fn positions(part: &Part) -> Vec<(usize, Fraction, Fraction, u8)> {
        let measures = part.measures().iter().enumerate();
        measures
            .flat_map(|(index, measure)| {
                measure.elements().iter().map(move |(offset, element)| {
                    let key = element.as_note().unwrap().midi();
                    (index, *offset, element.quarter_length(), key)
                })
            })
            .collect()
    }

    fn reread(midi: &MidiFile) -> MidiFile {
        MidiFile::from_bytes(&midi.to_bytes()).unwrap()
    }

    #[test]
    fn test_midi_file_to_score() {
        let mut midi = MidiFile::new();
        let track = midi.add_track();
        track.add_time_signature(0, 3, 4);
        track.add_time_signature(1440, 2, 4);
        track.add_tempo(0, 90.0);
        track.add_tempo(4800, 60.0);
        let track = midi.add_track();
        track.set_name("Piano");
        track.add_program_change(0, 3, 40);
        track.add_note(0, 480, 3, 60, 90);
        track.add_note(1440, 240, 3, 61, 90);
        track.add_note(2400, 480, 3, 62, 90);

        let score = Score::from(&reread(&midi));
        assert_eq!(score.num_parts(), 1);
        assert!((score.tempo().unwrap().bpm() - 90.0).abs() < 1e-3);
        assert_eq!(score.time_signature(), Some(&TimeSignature::new(3, 4)));
        let part = &score.parts()[0];
        assert_eq!(part.name(), Some("Piano"));
        let instrument = part.instrument().unwrap();
        assert_eq!(instrument.name(), "Violin");
        assert_eq!(instrument.midi_channel(), Some(3));
        let zero = Fraction::from(0);
        assert_eq!(
            positions(part),
            [
                (0, zero, Fraction::from(1), 60),
                (1, zero, Fraction::new(1, 2), 61),
                (2, zero, Fraction::from(1), 62)
            ]
        );

        // The way back has the same notes and signatures.
        let again = MidiFile::from(&score);
        let notes = |midi: &MidiFile| -> Vec<_> {
            let track = &midi.tracks()[1];
            let notes = track.events().iter().filter(|event| event.key().is_some());
            notes.map(MidiEvent::to_string).collect()
        };
        assert_eq!(notes(&again), notes(&reread(&midi)));
        let signatures = Signatures::new(&again);
        assert_eq!(signatures.time.len(), 2);
        assert_eq!(signatures.time[1].0, 1440);
    }

    #[test]
    fn test_first_track_with_notes_is_kept() {
        let mut midi = MidiFile::new();
        for key in [60, 61] {
            midi.add_track().add_note(0, 480, 0, key, 90);
        }
        assert_eq!(Score::from(&midi).num_parts(), 2);
    }

    #[test]
    fn test_quantization() {
        let mut midi = MidiFile::new();
        let track = midi.add_track();
        track.add_note(7, 460, 0, 60, 90);
        track.add_note(475, 10, 0, 61, 90);
        let score = MidiToScore::new().with_quantization(120).convert(&midi);
        assert_eq!(
            positions(&score.parts()[0]),
            [
                (0, Fraction::from(0), Fraction::from(1), 60),
                (0, Fraction::from(1), Fraction::new(1, 4), 61)
            ]
        );
    }

    #[test]
    fn test_voice_separation() {
        let mut midi = MidiFile::new();
        let track = midi.add_track();
        track.add_note(0, 960, 0, 72, 90);
        track.add_note(0, 480, 0, 60, 90);
        track.add_note(480, 480, 0, 62, 90);
        let score = MidiToScore::new()
            .with_voice_separation(true)
            .convert(&midi);
        let keys: Vec<Vec<u8>> = score
            .parts()
            .iter()
            .map(|part| part.notes().map(Note::midi).collect())
            .collect();
        assert_eq!(keys, [vec![72], vec![60, 62]]);
    }

    #[test]
    fn test_tied_notes_sound_once() {
        let mut score = Score::new();
        score.set_time_signature(TimeSignature::new(3, 4));
        let mut part = Part::new();
        for (number, tie) in [(1, Tie::start()), (2, Tie::stop())] {
            let mut note = Note::new(
                Pitch::from_midi(60),
                Duration::from_quarter_length(Fraction::from(3)),
            );
            note.set_tie(Some(tie));
            let mut measure = Measure::new(number);
            measure.append(MusicElement::Note(note));
            part.add_measure(measure);
        }
        score.add_part(part);
        let midi = ScoreToMidi::new().convert(&score);
        let ticks: Vec<_> = midi.tracks()[1].events().iter().map(|e| e.tick()).collect();
        assert_eq!(ticks, [0, 2880, 2880]);
    }

    #[test]
    fn test_parts_avoid_the_percussion_channel() {
        let mut score = Score::new();
        for _ in 0..20 {
            let mut part = Part::new();
            part.set_instrument(Instrument::piano());
            score.add_part(part);
        }
        let midi = ScoreToMidi::new().convert(&score);
        let channels: Vec<_> = midi.tracks()[1..]
            .iter()
            .filter_map(|track| track.events()[0].channel())
            .collect();
        assert_eq!(channels[8..11], [8, 10, 11]);
        assert_eq!(channels[14..16], [15, 0]);
    }
}
