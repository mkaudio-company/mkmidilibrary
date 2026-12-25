[![](https://img.shields.io/crates/v/mkmidilibrary.svg)](https://crates.io/crates/mkmidilibrary)
[![](https://img.shields.io/crates/l/mkmidilibrary.svg)](https://crates.io/crates/mkmidilibrary)
[![](https://docs.rs/mkmidilibrary/badge.svg)](https://docs.rs/mkmidilibrary/)

# mkmidilibrary

A comprehensive Rust library for music notation, MIDI file I/O, and real-time MIDI communication.

## Overview

mkmidilibrary is a Rust translation and unification of three popular music libraries:
- **music21** (Python) → Music notation and analysis
- **midifile** (C++) → MIDI file reading/writing
- **rtmidi** (C++) → Real-time MIDI I/O

## Features

- **Core Music Primitives**: Pitch, Duration, Note, Rest, Chord, Interval, Scale, Unpitched
- **Stream Hierarchy**: Score, Part, Measure, Voice containers, with a full `music21`-style
  operation set (`flatten`/`recurse`, `chordify`/`implode`, `explode`/`voicesToParts`,
  `makeMeasures`/`makeTies`/`makeBeams`/`makeAccidentals`/`makeNotation`, `quantize`/`sliceBy*`,
  whole-container `transpose`/`augmentOrDiminish`, `expandRepeats`, and more)
- **MIDI File I/O**: Read and write Standard MIDI Files (SMF), including Format 0/1
  track join/split, tick-state conversion, and tempo-aware time mapping
- **Real-time MIDI**: MIDI input/output on macOS (CoreMIDI), Linux (ALSA) and Windows (Windows MM)
- **Music Notation**: Clefs, key signatures, meter (including additive/summed time signatures and
  beat-hierarchy/beaming), dynamics (including Spanner-based hairpins), articulations, and
  ornament realization (trills/turns/mordents)
- **Score Rendering**: Graphical rendering via mkgraphic (optional)
- **Music Analysis**: Chord identification and Forte set-class labels, roman numeral analysis
  (parsing and pitch realization, both directions), 5 key-finding algorithms, floating-key/
  modulation tracking, chord reduction, and melodic analysis (ambitus, interval diversity)

## Installation

Add to your `Cargo.toml`:

```toml
[dependencies]
mkmidilibrary = "0.3"
```

### Feature Flags

- `realtime` - Real-time MIDI I/O (enabled by default)
- `graphics` - Score rendering with mkgraphic (enabled by default)

To disable optional features:

```toml
[dependencies]
mkmidilibrary = { version = "0.3.0", default-features = false }
```

## Quick Start

### Creating Notes and Chords

```rust
use mkmidilibrary::prelude::*;

// Create a pitch (Middle C)
let pitch = Pitch::from_parts(Step::C, Some(4), None);

// Create notes with different durations
let quarter_note = Note::quarter(pitch.clone());
let half_note = Note::half(pitch.clone());
let dotted_quarter = Note::new(pitch.clone(), Duration::from_type(DurationType::Quarter, 1));

// Create a C major chord
let c_major = Chord::major_triad(Pitch::from_parts(Step::C, Some(4), None));
```

### Building a Score

```rust
use mkmidilibrary::prelude::*;

// Create a new score
let mut score = Score::new();
score.set_title("My Composition");

// Create a part
let mut part = Part::with_name("Piano");

// Create a measure with time signature
let mut measure = Measure::new(1);
measure.set_time_signature(TimeSignature::new(4, 4));

// Add notes
measure.append(MusicElement::Note(Note::quarter(Pitch::from_parts(Step::C, Some(4), None))));
measure.append(MusicElement::Note(Note::quarter(Pitch::from_parts(Step::E, Some(4), None))));
measure.append(MusicElement::Note(Note::quarter(Pitch::from_parts(Step::G, Some(4), None))));
measure.append(MusicElement::Note(Note::quarter(Pitch::from_parts(Step::C, Some(5), None))));

part.add_measure(measure);
score.add_part(part);
```

### MIDI File I/O

```rust
use mkmidilibrary::midi::{MidiFile, MidiMessage};

// Read a MIDI file
let midi = MidiFile::read("song.mid")?;
println!("Tracks: {}", midi.num_tracks());
println!("Ticks per quarter: {}", midi.ticks_per_quarter());

// Create a new MIDI file
let mut midi = MidiFile::new();
midi.set_ticks_per_quarter(480);

let track = midi.add_track();
track.add_note(0, 480, 0, 60, 100); // C4 quarter note
track.add_note(480, 480, 0, 64, 100); // E4 quarter note

midi.write("output.mid")?;
```

### Real-time MIDI

```rust
use mkmidilibrary::realtime::{MidiInput, MidiOutput};

// List available ports
let input = MidiInput::new("My App")?;
for port in input.ports() {
    println!("Input: {}", port.name());
}

let mut output = MidiOutput::new("My App")?;
for port in output.ports() {
    println!("Output: {}", port.name());
}

// Open a port and send a note
output.open_port(0, "Out")?;
output.send_message(&[0x90, 60, 100])?; // Note On
output.send_message(&[0x80, 60, 0])?;   // Note Off
```

### Score Rendering

```rust
use mkmidilibrary::render::{ScoreRenderer, RenderConfig, render_score_to_image};

// Create a renderer
let renderer = ScoreRenderer::new();

// Render to PNG
let config = RenderConfig::default();
if let Some(png_data) = render_score_to_image(&score, &config) {
    std::fs::write("score.png", png_data)?;
}
```

## Module Structure

```
mkmidilibrary/
├── core/           # Music primitives (Pitch, Duration, Note, etc.)
├── stream/         # Container hierarchy (Score, Part, Measure, Voice)
├── midi/           # MIDI file I/O and translation
├── realtime/       # Real-time MIDI I/O (platform-specific)
├── notation/       # Musical notation elements
├── render/         # Graphical rendering (requires "graphics" feature)
└── analysis/       # Music analysis tools
```

## Platform Support

| Platform | Real-time MIDI Backend |
|----------|----------------------|
| macOS    | CoreMIDI (fully implemented and tested) |
| Linux    | ALSA sequencer (implemented; compiled but not yet tested with devices) |
| Windows  | Windows MM (implemented; compiled but not yet tested with devices) |

## Known Limitations

- Rendered clefs and flats are simplified shapes, not glyphs of a music font.
- `Chord::common_name` knows the usual chords, not every name in music21's table.
- Handbell, woodwind and brass techniques are generic markers.
- The Linux and Windows real-time backends have not been tested with devices.

## Changelog

### Unreleased

**Added**
- Binasc text: `MidiFile::from_binasc`/`to_binasc`, `binasc_to_bytes` and `bytes_to_binasc`.
- MIDI Tuning Standard messages: `MidiTuning` builds bulk dumps, dump requests, single-note changes and scale/octave tunings.
- `Chord::forte_class` covers chords of 3 to 9 different pitch classes. `forte_class_tn` tells inversions apart (`3-11A`, `3-11B`).
- Secondary beams, including partial ones: `Beam::beams_at`, `BeamType::PartialLeft` and `PartialRight`.
- `ledger_lines` and `best_clef_among`; clefs are chosen by the number of ledger lines.

**Changed**
- `Score::chordify` keeps measures, time and key signatures, ties notes over slices and bar lines, and removes duplicate pitches.
- `best_time_signature` finds compound meters and rounds odd lengths up.
- Key finding includes chords and gives the usual spelling (B-flat, not A-sharp).
- `beat_strength` follows the whole beat hierarchy: 1, 0.25, 0.5, 0.25 in 4/4.
- Normal order and prime form are right for any input order. Prime forms are Rahn's, which differ from Forte's for six set classes.
- Mordents hold the main note, and triplet quarter notes are no longer beamed.
- Durations are parsed from exact decimals. A zero denominator, negative and non-finite values are errors.
- `MidiError` and `BeamType` have new variants, so an exhaustive `match` needs new arms.

### 0.3.0

**Real-time MIDI**
- Added the ALSA (Linux) and Windows MM backends, in place of stubs.
- Packets with several messages are split, and long SysEx messages are joined.
- A callback stays set when a port is closed and opened again; `set_config` takes effect at once.
- `set_buffer_size` works on Windows. The queue is cleared when a port is opened.

**MIDI files**
- A file that was read can be converted to a score: its notes were not linked, so the score was empty.
- SysEx events are read and written with their length. Files written before had an extra `F7` in SysEx data and could not be read back correctly.
- Damaged files give an error instead of a panic, and unknown chunks are skipped.
- Track names are read and written, and each track gets exactly one end-of-track event.
- Note links stay with their events when a track is sorted or changed.
- Writing and time conversion work for delta and absolute ticks alike. `set_millisecond_ticks` keeps times with tempo changes.
- Writing and time conversion of large files are faster.

**Scores**
- MIDI to score: quantization, voice separation, time signatures, instruments and the first tempo and key are used.
- Score to MIDI: tied notes sound once; changes of time and key signature and the channels of instruments are written.
- `KeySignature::as_key` gives the right tonic for church modes. `transpose_pitch_from_c` and `derive_by_degree` spell pitches correctly.
- `get_higher_enharmonic`/`get_lower_enharmonic` no longer give a different pitch where no accidental can express it.
- `Part::make_ties` places notes over several measures correctly.
- Exported `Instrument`, `Placement`, `Syllabic`, `ColorScheme` and `NoteConfig`.

**Rendering**
- Scores are drawn with their clefs, key and time signatures, chords, rests and bar numbers, and notes are placed within their measures.
- Notes are placed by their spelling, and accidentals are only drawn where needed.
- The elements draw themselves in a mkgraphic window. Added `pitch_to_staff_position`.

## License

MIT License

## Contributing

Contributions are welcome! Please feel free to submit issues and pull requests.
