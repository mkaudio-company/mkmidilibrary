//! MIDI file I/O
//!
//! This module provides reading and writing of Standard MIDI Files (SMF).

use std::cell::RefCell;
use std::fs;
use std::path::Path;

use super::event::{MidiEvent, NoteSortOrder};
use super::message::{MetaEvent, MidiMessage, read_varlen, write_varlen};
use super::track::MidiTrack;
use super::{MidiError, MidiFormat, binasc_to_bytes, bytes_to_binasc};

/// Whether a `MidiFile`'s tracks are stored separately or have been merged
/// into a single track by `join_tracks`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum TrackState {
    /// Tracks are stored separately (the normal state for a multi-track file).
    #[default]
    Split,
    /// All events have been merged into a single track (`tracks[0]`), with
    /// each event's `track()` field recording which original track it came
    /// from, so `split_tracks()` can restore the original layout exactly.
    Joined,
}

/// The tick representation currently used across a `MidiFile`'s tracks.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TickState {
    /// Every track uses absolute tick timing.
    Absolute,
    /// Every track uses delta tick timing.
    Delta,
    /// Tracks disagree (some absolute, some delta) — not a normal state.
    Mixed,
}

/// A Standard MIDI File
#[derive(Debug, Clone)]
pub struct MidiFile {
    /// MIDI file format (0, 1, or 2)
    format: MidiFormat,
    /// Ticks per quarter note (timing resolution)
    ticks_per_quarter: u16,
    /// Tracks in this file
    tracks: Vec<MidiTrack>,
    /// Whether `tracks` currently holds separate tracks or a single
    /// `join_tracks`-merged track that can be restored with `split_tracks`.
    track_state: TrackState,
    /// Names of the tracks that `join_tracks` has merged
    joined_names: Vec<Option<String>>,
    /// Time map for tick-to-seconds conversion. Lazily rebuilt by `build_time_map`,
    /// which needs to run from `&self` accessors (e.g. `ticks_to_seconds`), hence
    /// the interior mutability.
    time_map: RefCell<Option<TimeMap>>,
}

impl MidiFile {
    /// Create a new empty MIDI file
    pub fn new() -> Self {
        Self::with_format(MidiFormat::MultiTrack, 480)
    }

    /// Create a MIDI file with specified format and resolution
    pub fn with_format(format: MidiFormat, ticks_per_quarter: u16) -> Self {
        Self {
            format,
            ticks_per_quarter,
            tracks: Vec::new(),
            track_state: TrackState::Split,
            joined_names: Vec::new(),
            time_map: RefCell::new(None),
        }
    }

    /// Read a MIDI file from disk
    pub fn read(path: impl AsRef<Path>) -> Result<Self, MidiError> {
        Self::from_bytes(&fs::read(path)?)
    }

    /// Parse MIDI file from bytes
    pub fn from_bytes(data: &[u8]) -> Result<Self, MidiError> {
        if data.len() < 14 {
            return Err(MidiError::InvalidHeader);
        }

        // Parse header chunk
        if &data[0..4] != b"MThd" {
            return Err(MidiError::InvalidHeader);
        }

        let header_len = read_u32_be(&data[4..8]);
        if header_len < 6 {
            return Err(MidiError::InvalidHeader);
        }

        let format = MidiFormat::try_from(read_u16_be(&data[8..10]))?;
        let num_tracks = read_u16_be(&data[10..12]) as usize;
        let raw_division = read_u16_be(&data[12..14]);

        // SMPTE-style timing: top byte is frames-per-second stored as a negative
        // two's-complement i8 (e.g. -24/-25/-29/-30), bottom byte is the subframe
        // (ticks-per-frame) resolution. Convert to an effective ticks-per-quarter
        // value (frames_per_second * subframes), matching upstream midifile's
        // handling. This is a one-way conversion: writing the file back out emits
        // a plain (non-SMPTE) PPQN header at this resolution rather than
        // reproducing the original SMPTE division bytes.
        let ticks_per_quarter = if raw_division & 0x8000 != 0 {
            let frames_per_second = ((raw_division >> 8) as u8 as i8).unsigned_abs() as u16;
            let subframes = raw_division & 0xFF;
            frames_per_second.saturating_mul(subframes)
        } else {
            raw_division
        };

        if ticks_per_quarter == 0 {
            return Err(MidiError::InvalidHeader);
        }
        let mut midi_file = Self::with_format(format, ticks_per_quarter);

        // Parse track chunks
        let mut rest = data.get(8 + header_len as usize..).unwrap_or_default();
        while midi_file.tracks.len() < num_tracks && rest.len() >= 8 {
            let (header, body) = rest.split_at(8);
            let len = read_u32_be(&header[4..]) as usize;
            if &header[..4] != b"MTrk" {
                // Readers have to skip chunks that they don't know.
                rest = body.get(len..).unwrap_or_default();
                continue;
            }
            let track = body.get(..len).ok_or(MidiError::UnexpectedEof)?;
            rest = &body[len..];

            let mut track = parse_track(track)?;
            // Preserve the file's original event order as a tie-break, matching
            // upstream midifile's automatic markSequence() right after reading.
            track.mark_sequence();
            midi_file.tracks.push(track);
        }

        Ok(midi_file)
    }

    /// Write MIDI file to disk
    pub fn write(&self, path: impl AsRef<Path>) -> Result<(), MidiError> {
        Ok(fs::write(path, self.to_bytes())?)
    }

    /// Convert to bytes
    pub fn to_bytes(&self) -> Vec<u8> {
        let mut data = Vec::new();

        // Header chunk
        data.extend(b"MThd");
        data.extend(&6u32.to_be_bytes());
        data.extend(&(self.format as u16).to_be_bytes());
        data.extend(&(self.tracks.len() as u16).to_be_bytes());
        data.extend(&self.ticks_per_quarter.to_be_bytes());

        // Track chunks
        for track in &self.tracks {
            data.extend(b"MTrk");
            let start = data.len();
            data.extend(0u32.to_be_bytes());
            encode_track(track, &mut data);
            let len = (data.len() - start - 4) as u32;
            data[start..start + 4].copy_from_slice(&len.to_be_bytes());
        }

        data
    }

    /// Parse a MIDI file from Binasc text (see `binasc_to_bytes`)
    pub fn from_binasc(text: &str) -> Result<Self, MidiError> {
        Self::from_bytes(&binasc_to_bytes(text)?)
    }

    /// Write this file as Binasc text, with `comments` that explain it
    /// (see `bytes_to_binasc`)
    pub fn to_binasc(&self, comments: bool) -> Result<String, MidiError> {
        bytes_to_binasc(&self.to_bytes(), comments)
    }

    /// Get the format
    pub fn format(&self) -> MidiFormat {
        self.format
    }

    /// Set the format
    pub fn set_format(&mut self, format: MidiFormat) {
        self.format = format;
    }

    /// Get ticks per quarter note
    pub fn ticks_per_quarter(&self) -> u16 {
        self.ticks_per_quarter
    }

    /// Set ticks per quarter note
    pub fn set_ticks_per_quarter(&mut self, tpq: u16) {
        self.ticks_per_quarter = tpq;
        *self.time_map.borrow_mut() = None; // Invalidate time map
    }

    /// Get all tracks
    pub fn tracks(&self) -> &[MidiTrack] {
        &self.tracks
    }

    /// Get mutable tracks
    pub fn tracks_mut(&mut self) -> &mut Vec<MidiTrack> {
        *self.time_map.borrow_mut() = None; // Invalidate time map
        &mut self.tracks
    }

    /// Get a specific track
    pub fn track(&self, index: usize) -> Option<&MidiTrack> {
        self.tracks.get(index)
    }

    /// Get a mutable specific track
    pub fn track_mut(&mut self, index: usize) -> Option<&mut MidiTrack> {
        *self.time_map.borrow_mut() = None;
        self.tracks.get_mut(index)
    }

    /// Get number of tracks
    pub fn num_tracks(&self) -> usize {
        self.tracks.len()
    }

    /// Get a mutable specific track, or an error if there is none
    fn track_or_error(&mut self, index: usize) -> Result<&mut MidiTrack, MidiError> {
        self.track_mut(index)
            .ok_or(MidiError::TrackOutOfBounds(index))
    }

    /// Add a new track and return a mutable reference to it
    pub fn add_track(&mut self) -> &mut MidiTrack {
        *self.time_map.borrow_mut() = None;
        self.tracks.push(MidiTrack::new());
        self.tracks.last_mut().unwrap()
    }

    /// Add an existing track
    pub fn add_track_from(&mut self, track: MidiTrack) {
        *self.time_map.borrow_mut() = None;
        self.tracks.push(track);
    }

    /// Delete a track
    pub fn delete_track(&mut self, index: usize) -> Option<MidiTrack> {
        if index < self.tracks.len() {
            *self.time_map.borrow_mut() = None;
            Some(self.tracks.remove(index))
        } else {
            None
        }
    }

    /// Merge all tracks into a single track (Format 0)
    pub fn merge_tracks(&mut self) {
        if self.tracks.is_empty() {
            return;
        }

        let mut merged = MidiTrack::new();
        for track in &self.tracks {
            merged.merge(track);
        }
        merged.sort();

        self.tracks.clear();
        self.tracks.push(merged);
        self.format = MidiFormat::SingleTrack;
        // This is a lossy, one-way merge (unlike `join_tracks`), so it does
        // not leave the file in the reversible "joined" state.
        self.track_state = TrackState::Split;
        *self.time_map.borrow_mut() = None;
    }

    /// Get the current track layout state (see `TrackState`).
    pub fn track_state(&self) -> TrackState {
        self.track_state
    }

    /// Whether `join_tracks` has merged all tracks into a single track.
    pub fn has_joined_tracks(&self) -> bool {
        self.track_state == TrackState::Joined
    }

    /// Whether tracks are currently stored separately (the normal state).
    pub fn has_split_tracks(&self) -> bool {
        self.track_state == TrackState::Split
    }

    /// Get the original track index an event belonged to before `join_tracks`
    /// merged everything into one track (recorded via `MidiEvent::track`).
    pub fn get_split_track(&self, event: &MidiEvent) -> usize {
        event.track()
    }

    /// Merge all tracks into a single track (`tracks[0]`), recording each
    /// event's original track index (via `MidiEvent::set_track`) so
    /// `split_tracks()` can restore the exact original layout later. Unlike
    /// `merge_tracks`, this is reversible and does not change `format`. A
    /// no-op if tracks are already joined.
    pub fn join_tracks(&mut self) {
        if self.track_state == TrackState::Joined {
            return;
        }

        let mut joined = MidiTrack::new();
        for (track_index, track) in self.tracks.iter().enumerate() {
            for (tick, event) in track.absolute_events() {
                let mut event = event.clone();
                event.set_tick(tick);
                event.set_track(track_index);
                event.unlink_event();
                joined.add_event(event);
            }
        }
        joined.mark_sequence();
        joined.sort();

        self.joined_names = self
            .tracks
            .iter()
            .map(|track| track.name().map(String::from))
            .collect();
        self.tracks = vec![joined];
        self.track_state = TrackState::Joined;
        *self.time_map.borrow_mut() = None;
    }

    /// Restore the track layout that was in effect before `join_tracks()`,
    /// using each event's recorded original track index. A no-op if tracks
    /// are not currently joined.
    pub fn split_tracks(&mut self) {
        if self.track_state != TrackState::Joined {
            return;
        }

        let joined = match self.tracks.first() {
            Some(t) => t,
            None => return,
        };

        let mut split: Vec<MidiTrack> = self
            .joined_names
            .drain(..)
            .map(|name| name.map_or_else(MidiTrack::new, MidiTrack::with_name))
            .collect();
        for (tick, event) in joined.absolute_events() {
            let track_index = event.track();
            if track_index >= split.len() {
                split.resize_with(track_index + 1, MidiTrack::new);
            }
            let mut event = event.clone();
            event.set_tick(tick);
            event.unlink_event();
            split[track_index].add_event(event);
        }
        for track in &mut split {
            track.sort();
        }

        self.tracks = split;
        self.track_state = TrackState::Split;
        *self.time_map.borrow_mut() = None;
    }

    /// Split track 0 by channel (for Format 0 -> Format 1 conversion). Joins
    /// all tracks first (matching upstream midifile's `splitTracksByChannel`,
    /// which calls `joinTracks()` internally), so this produces correct
    /// results regardless of how many tracks currently exist — previously
    /// this only read `tracks[0]` and silently discarded every other track.
    pub fn split_tracks_by_channel(&mut self) {
        if self.tracks.is_empty() {
            return;
        }

        self.join_tracks();

        let source = &self.tracks[0];
        let mut channel_tracks: Vec<MidiTrack> = (0..16).map(|_| MidiTrack::new()).collect();
        let mut tempo_track = MidiTrack::with_name("Tempo");

        for (tick, event) in source.absolute_events() {
            let mut event = event.clone();
            event.set_tick(tick);
            event.unlink_event();
            match event.channel() {
                Some(channel) => channel_tracks[channel as usize & 0x0F].add_event(event),
                // Names of the original tracks fit none of the new ones.
                None if matches!(event.message(), MidiMessage::Meta(MetaEvent::TrackName(_))) => {}
                // Meta events and system messages
                None => tempo_track.add_event(event),
            }
        }

        // Remove empty tracks
        let mut new_tracks = vec![tempo_track];
        for (i, track) in channel_tracks.into_iter().enumerate() {
            if !track.is_empty() {
                let mut t = track;
                t.set_name(format!("Channel {}", i));
                new_tracks.push(t);
            }
        }

        self.tracks = new_tracks;
        self.format = MidiFormat::MultiTrack;
        self.track_state = TrackState::Split;
        *self.time_map.borrow_mut() = None;
    }

    /// Get the total duration in ticks
    pub fn total_ticks(&self) -> u64 {
        self.tracks.iter().map(|t| t.last_tick()).max().unwrap_or(0)
    }

    /// Get the total duration expressed in quarter notes.
    pub fn get_file_duration_in_quarters(&self) -> f64 {
        self.total_ticks() as f64 / self.ticks_per_quarter.max(1) as f64
    }

    /// Whether every track currently uses absolute tick timing.
    pub fn is_absolute_ticks(&self) -> bool {
        self.tracks.iter().all(|t| t.is_absolute_time())
    }

    /// Whether every track currently uses delta tick timing.
    pub fn is_delta_ticks(&self) -> bool {
        self.tracks.iter().all(|t| !t.is_absolute_time())
    }

    /// Get the current tick representation across all tracks.
    pub fn get_tick_state(&self) -> TickState {
        if self.is_absolute_ticks() {
            TickState::Absolute
        } else if self.is_delta_ticks() {
            TickState::Delta
        } else {
            TickState::Mixed
        }
    }

    /// Convert every track to absolute tick timing.
    pub fn make_absolute_ticks(&mut self) {
        for track in &mut self.tracks {
            track.make_absolute_times();
        }
        *self.time_map.borrow_mut() = None;
    }

    /// Convert every track to delta tick timing.
    pub fn make_delta_ticks(&mut self) {
        for track in &mut self.tracks {
            track.make_delta_times();
        }
        *self.time_map.borrow_mut() = None;
    }

    /// Append `count` new empty tracks.
    pub fn add_tracks(&mut self, count: usize) {
        for _ in 0..count {
            self.tracks.push(MidiTrack::new());
        }
        *self.time_map.borrow_mut() = None;
    }

    /// Reserve capacity for at least `additional` more events in a track.
    pub fn allocate_events(&mut self, track: usize, additional: usize) -> Result<(), MidiError> {
        self.track_or_error(track)?.reserve(additional);
        Ok(())
    }

    /// Remove tracks that contain no events.
    pub fn remove_empties(&mut self) {
        self.tracks.retain(|t| !t.is_empty());
        *self.time_map.borrow_mut() = None;
    }

    /// The number of tracks this file would have if split into Format 1
    /// layout by channel (one tempo/meta track plus one per channel in use),
    /// without actually performing the split.
    pub fn get_track_count_as_type1(&self) -> usize {
        let mut channels_used = [false; 16];
        for track in &self.tracks {
            for event in track.events() {
                if let Some(ch) = event.channel() {
                    channels_used[ch as usize & 0x0F] = true;
                }
            }
        }
        1 + channels_used.iter().filter(|&&used| used).count()
    }

    /// Merge the track at `index2` into the track at `index1` and remove
    /// `index2`, unlike `merge_tracks` which merges every track at once.
    pub fn merge_two_tracks(&mut self, index1: usize, index2: usize) -> Result<(), MidiError> {
        let len = self.tracks.len();
        if index1 >= len || index2 >= len {
            return Err(MidiError::TrackOutOfBounds(index1.max(index2)));
        }
        if index1 == index2 {
            return Ok(());
        }

        let other = self.tracks[index2].clone();
        self.tracks[index1].merge(&other);
        self.tracks[index1].sort();
        self.tracks.remove(index2);
        *self.time_map.borrow_mut() = None;
        Ok(())
    }

    /// Rescale the file so that each tick represents exactly one
    /// millisecond. Events keep their time in seconds. As this needs a
    /// constant tempo, the first tempo event (or 120 BPM if none) then
    /// applies to the whole file, and all others are removed.
    pub fn set_millisecond_ticks(&mut self) {
        self.make_absolute_ticks();
        self.build_time_map();
        let Some(time_map) = self.time_map.take() else {
            return;
        };

        // The first tempo sets the resolution, if it fits.
        let us_per_quarter = time_map.points[0].2;
        let ticks_per_quarter = (us_per_quarter as f64 / 1000.0).round();
        let ticks_per_quarter = ticks_per_quarter.clamp(1.0, 32767.0) as u16;
        let tempo = MetaEvent::Tempo(ticks_per_quarter as u32 * 1000);

        for track in &mut self.tracks {
            while let Some(index) = track
                .events()
                .iter()
                .position(|event| matches!(event.message(), MidiMessage::Meta(MetaEvent::Tempo(_))))
            {
                track.remove_event(index);
            }
            for event in track.events_mut() {
                let milliseconds = time_map.ticks_to_seconds(event.tick()) * 1000.0;
                event.set_tick(milliseconds.round() as u64);
            }
        }
        if let Some(track) = self.tracks.first_mut() {
            track.insert_event(0, MidiEvent::new(0, MidiMessage::Meta(tempo)));
        }

        self.ticks_per_quarter = ticks_per_quarter;
    }

    /// Get the total duration in seconds
    pub fn total_seconds(&self) -> f64 {
        self.build_time_map();
        self.ticks_to_seconds(self.total_ticks())
    }

    /// Convert ticks to seconds
    pub fn ticks_to_seconds(&self, ticks: u64) -> f64 {
        self.build_time_map();
        self.time_map
            .borrow()
            .as_ref()
            .unwrap()
            .ticks_to_seconds(ticks)
    }

    /// Convert seconds to ticks
    pub fn seconds_to_ticks(&self, seconds: f64) -> u64 {
        self.build_time_map();
        self.time_map
            .borrow()
            .as_ref()
            .unwrap()
            .seconds_to_ticks(seconds)
    }

    /// Build the time map for tempo conversion
    fn build_time_map(&self) {
        if self.time_map.borrow().is_some() {
            return;
        }

        // Collect all tempo events from all tracks
        let mut tempo_events: Vec<(u64, u32)> = Vec::new();
        for track in &self.tracks {
            for (tick, event) in track.absolute_events() {
                if let MidiMessage::Meta(MetaEvent::Tempo(us)) = event.message() {
                    tempo_events.push((tick, *us));
                }
            }
        }

        tempo_events.sort_by_key(|(tick, _)| *tick);

        *self.time_map.borrow_mut() = Some(TimeMap::new(tempo_events, self.ticks_per_quarter));
    }

    /// Add a note to a track
    pub fn add_note(
        &mut self,
        track: usize,
        start_tick: u64,
        duration: u64,
        channel: u8,
        key: u8,
        velocity: u8,
    ) -> Result<(), MidiError> {
        self.track_or_error(track)?
            .add_note(start_tick, duration, channel, key, velocity);
        Ok(())
    }

    /// Add a tempo change
    pub fn add_tempo(&mut self, track: usize, tick: u64, bpm: f64) -> Result<(), MidiError> {
        self.track_or_error(track)?.add_tempo(tick, bpm);
        Ok(())
    }

    /// Add a time signature
    pub fn add_time_signature(
        &mut self,
        track: usize,
        tick: u64,
        numerator: u8,
        denominator: u8,
    ) -> Result<(), MidiError> {
        self.track_or_error(track)?
            .add_time_signature(tick, numerator, denominator);
        Ok(())
    }

    /// Add a compound-meter time signature (e.g. 6/8)
    pub fn add_compound_time_signature(
        &mut self,
        track: usize,
        tick: u64,
        numerator: u8,
        denominator: u8,
    ) -> Result<(), MidiError> {
        self.track_or_error(track)?
            .add_compound_time_signature(tick, numerator, denominator);
        Ok(())
    }

    /// Add a key signature
    pub fn add_key_signature(
        &mut self,
        track: usize,
        tick: u64,
        sharps: i8,
        minor: bool,
    ) -> Result<(), MidiError> {
        self.track_or_error(track)?
            .add_key_signature(tick, sharps, minor);
        Ok(())
    }

    /// Add a pitch bend event
    pub fn add_pitch_bend(
        &mut self,
        track: usize,
        tick: u64,
        channel: u8,
        value: u16,
    ) -> Result<(), MidiError> {
        self.track_or_error(track)?
            .add_pitch_bend(tick, channel, value);
        Ok(())
    }

    /// Add a controller (control change) event
    pub fn add_controller(
        &mut self,
        track: usize,
        tick: u64,
        channel: u8,
        controller: u8,
        value: u8,
    ) -> Result<(), MidiError> {
        self.track_or_error(track)?
            .add_controller(tick, channel, controller, value);
        Ok(())
    }

    /// Add a sustain pedal event with an explicit value
    pub fn add_sustain(
        &mut self,
        track: usize,
        tick: u64,
        channel: u8,
        value: u8,
    ) -> Result<(), MidiError> {
        self.track_or_error(track)?
            .add_sustain(tick, channel, value);
        Ok(())
    }

    /// Add a sustain pedal on event
    pub fn add_sustain_on(
        &mut self,
        track: usize,
        tick: u64,
        channel: u8,
    ) -> Result<(), MidiError> {
        self.add_sustain(track, tick, channel, 127)
    }

    /// Add a sustain pedal off event
    pub fn add_sustain_off(
        &mut self,
        track: usize,
        tick: u64,
        channel: u8,
    ) -> Result<(), MidiError> {
        self.add_sustain(track, tick, channel, 0)
    }

    /// Add a patch (program) change event
    pub fn add_patch_change(
        &mut self,
        track: usize,
        tick: u64,
        channel: u8,
        program: u8,
    ) -> Result<(), MidiError> {
        self.track_or_error(track)?
            .add_patch_change(tick, channel, program);
        Ok(())
    }

    /// Add a generic meta event
    pub fn add_meta_event(
        &mut self,
        track: usize,
        tick: u64,
        meta: MetaEvent,
    ) -> Result<(), MidiError> {
        self.track_or_error(track)?.add_meta_event(tick, meta);
        Ok(())
    }

    /// Add a text meta event
    pub fn add_text(
        &mut self,
        track: usize,
        tick: u64,
        text: impl Into<String>,
    ) -> Result<(), MidiError> {
        self.add_meta_event(track, tick, MetaEvent::Text(text.into()))
    }

    /// Add a copyright meta event
    pub fn add_copyright(
        &mut self,
        track: usize,
        tick: u64,
        text: impl Into<String>,
    ) -> Result<(), MidiError> {
        self.add_meta_event(track, tick, MetaEvent::Copyright(text.into()))
    }

    /// Add a track name meta event
    pub fn add_track_name(
        &mut self,
        track: usize,
        tick: u64,
        name: impl Into<String>,
    ) -> Result<(), MidiError> {
        self.add_meta_event(track, tick, MetaEvent::TrackName(name.into()))
    }

    /// Add an instrument name meta event
    pub fn add_instrument_name(
        &mut self,
        track: usize,
        tick: u64,
        name: impl Into<String>,
    ) -> Result<(), MidiError> {
        self.add_meta_event(track, tick, MetaEvent::InstrumentName(name.into()))
    }

    /// Add a lyric meta event
    pub fn add_lyric(
        &mut self,
        track: usize,
        tick: u64,
        text: impl Into<String>,
    ) -> Result<(), MidiError> {
        self.add_meta_event(track, tick, MetaEvent::Lyric(text.into()))
    }

    /// Add a marker meta event
    pub fn add_marker(
        &mut self,
        track: usize,
        tick: u64,
        text: impl Into<String>,
    ) -> Result<(), MidiError> {
        self.add_meta_event(track, tick, MetaEvent::Marker(text.into()))
    }

    /// Add a cue point meta event
    pub fn add_cue(
        &mut self,
        track: usize,
        tick: u64,
        text: impl Into<String>,
    ) -> Result<(), MidiError> {
        self.add_meta_event(track, tick, MetaEvent::CuePoint(text.into()))
    }

    /// Write the RPN sequence to set the pitch-bend range on a channel (see
    /// `MidiTrack::add_pitch_bend_range`).
    pub fn set_pitch_bend_range(
        &mut self,
        track: usize,
        tick: u64,
        channel: u8,
        semitones: u8,
        cents: u8,
    ) -> Result<(), MidiError> {
        self.track_or_error(track)?
            .add_pitch_bend_range(tick, channel, semitones, cents);
        Ok(())
    }

    /// Sort a single track with an explicit note-on/off tie-break order.
    pub fn sort_track(&mut self, index: usize, order: NoteSortOrder) -> Result<(), MidiError> {
        self.track_or_error(index)?.sort_with_order(order);
        Ok(())
    }

    /// Sort all tracks with an explicit note-on/off tie-break order.
    pub fn sort_tracks(&mut self, order: NoteSortOrder) {
        for track in &mut self.tracks {
            track.sort_with_order(order);
        }
        *self.time_map.borrow_mut() = None;
    }

    /// Ensure all tracks have end of track markers
    pub fn finalize(&mut self) {
        for track in &mut self.tracks {
            track.ensure_end_of_track();
        }
    }

    /// Link all note events across all tracks
    pub fn link_note_events(&mut self) {
        for track in &mut self.tracks {
            track.link_note_events();
        }
    }

    /// Update seconds for all events based on tempo map
    pub fn update_seconds(&mut self) {
        self.build_time_map();
        let time_map = self.time_map.borrow();
        let Some(time_map) = time_map.as_ref() else {
            return;
        };
        for track in &mut self.tracks {
            track.update_seconds(|tick| time_map.ticks_to_seconds(tick));
        }
    }
}

impl Default for MidiFile {
    fn default() -> Self {
        Self::new()
    }
}

/// Time map for tick-to-seconds conversion
#[derive(Debug, Clone)]
struct TimeMap {
    /// Tempo change points: (tick, seconds at that tick, microseconds per quarter)
    points: Vec<(u64, f64, u32)>,
    ticks_per_quarter: u16,
}

impl TimeMap {
    /// Creates a map from tempo events (tick, microseconds per quarter) in
    /// order of their ticks.
    fn new(tempo_events: Vec<(u64, u32)>, ticks_per_quarter: u16) -> Self {
        let mut map = Self {
            // Default 120 BPM until the first event
            points: vec![(0, 0.0, 500_000)],
            ticks_per_quarter: ticks_per_quarter.max(1),
        };
        for (tick, tempo) in tempo_events {
            let seconds = map.ticks_to_seconds(tick);
            if map.points.last().is_some_and(|point| point.0 == tick) {
                map.points.pop();
            }
            map.points.push((tick, seconds, tempo.max(1)));
        }
        map
    }

    /// Get the start tick, start time, and seconds per tick of a tempo region
    fn region(&self, index: usize) -> (u64, f64, f64) {
        let (tick, seconds, tempo) = self.points[index];
        let seconds_per_tick = tempo as f64 / 1_000_000.0 / self.ticks_per_quarter as f64;
        (tick, seconds, seconds_per_tick)
    }

    fn ticks_to_seconds(&self, ticks: u64) -> f64 {
        // The first point is at tick 0, so there is one before any tick.
        let index = self.points.partition_point(|point| point.0 <= ticks) - 1;
        let (start, seconds, seconds_per_tick) = self.region(index);
        seconds + (ticks - start) as f64 * seconds_per_tick
    }

    fn seconds_to_ticks(&self, seconds: f64) -> u64 {
        let index = self.points.partition_point(|point| point.1 <= seconds);
        let (start, start_seconds, seconds_per_tick) = self.region(index.saturating_sub(1));
        // Negative times become tick 0.
        start.saturating_add(((seconds - start_seconds) / seconds_per_tick).round() as u64)
    }
}

// Helper functions

fn read_u16_be(data: &[u8]) -> u16 {
    ((data[0] as u16) << 8) | data[1] as u16
}

fn read_u32_be(data: &[u8]) -> u32 {
    ((data[0] as u32) << 24) | ((data[1] as u32) << 16) | ((data[2] as u32) << 8) | data[3] as u32
}

fn parse_track(data: &[u8]) -> Result<MidiTrack, MidiError> {
    let mut track = MidiTrack::new();
    let mut rest = data;
    let mut running_status: Option<u8> = None;
    let mut tick: u64 = 0;
    // System exclusive message of which more parts follow, and its tick
    let mut open_sysex: Option<(u64, Vec<u8>)> = None;

    while !rest.is_empty() {
        // Read delta time
        let (delta, len) = read_varlen(rest).ok_or(MidiError::InvalidVarLen)?;
        rest = &rest[len..];
        tick += delta as u64;
        let Some(&status) = rest.first() else {
            break;
        };

        match status {
            0xFF => {
                let (meta, len) =
                    MetaEvent::from_bytes(&rest[1..]).ok_or(MidiError::UnexpectedEof)?;
                rest = &rest[1 + len..];
                running_status = None;
                if let MetaEvent::TrackName(name) = &meta
                    && track.name().is_none()
                {
                    track.set_name(name);
                }
                track.add_event(MidiEvent::new(tick, MidiMessage::Meta(meta)));
            }
            0xF0 | 0xF7 => {
                let (size, len) = read_varlen(&rest[1..]).ok_or(MidiError::InvalidVarLen)?;
                rest = &rest[1 + len..];
                let part = rest.get(..size as usize).ok_or(MidiError::UnexpectedEof)?;
                rest = &rest[part.len()..];
                running_status = None;

                let (start, mut sysex) = match open_sysex.take() {
                    Some(sysex) if status == 0xF7 => sysex,
                    _ if status == 0xF0 => (tick, Vec::new()),
                    _ => {
                        // Any bytes to send, such as a system message
                        if let Some((message, _)) = MidiMessage::from_bytes(part)
                            && !message.is_meta()
                        {
                            track.add_event(MidiEvent::new(tick, message));
                        }
                        continue;
                    }
                };
                sysex.extend(part);
                if sysex.last() == Some(&0xF7) {
                    sysex.pop();
                    track.add_event(MidiEvent::new(start, MidiMessage::SysEx(sysex)));
                } else {
                    open_sysex = Some((start, sysex));
                }
            }
            0xF1.. => return Err(MidiError::InvalidStatus(status)),
            _ => {
                let status = if status & 0x80 != 0 {
                    rest = &rest[1..];
                    status
                } else {
                    running_status.ok_or(MidiError::InvalidRunningStatus)?
                };
                running_status = Some(status);

                let mut message = [status, 0, 0];
                let len = rest.len().min(2);
                message[1..=len].copy_from_slice(&rest[..len]);
                let (message, len) =
                    MidiMessage::from_bytes(&message[..=len]).ok_or(MidiError::UnexpectedEof)?;
                rest = &rest[len - 1..];
                track.add_event(MidiEvent::new(tick, message));
            }
        }
    }

    // Some files leave out the end of the last message.
    if let Some((start, sysex)) = open_sysex {
        track.add_event(MidiEvent::new(start, MidiMessage::SysEx(sysex)));
    }
    Ok(track)
}

/// Append the events of a track, as they are in a file, to `data`
fn encode_track(track: &MidiTrack, data: &mut Vec<u8>) {
    let mut events: Vec<(u64, &MidiEvent)> = track.absolute_events().collect();
    // Events with delta times are in order already.
    if track.is_absolute_time() {
        events.sort_by_key(|&(_, event)| event);
    }

    let has_name = events
        .iter()
        .any(|(_, event)| matches!(event.message(), MidiMessage::Meta(MetaEvent::TrackName(_))));
    if let Some(name) = track.name().filter(|_| !has_name) {
        data.push(0);
        MetaEvent::TrackName(name.to_string()).write_bytes(data);
    }

    let mut previous: u64 = 0;
    for (tick, event) in events {
        write_varlen(data, tick - previous);
        previous = tick;

        match event.message() {
            MidiMessage::SysEx(sysex) => {
                data.push(0xF0);
                write_varlen(data, sysex.len() as u64 + 1);
                data.extend(sysex);
                data.push(0xF7);
            }
            message if message.is_meta() || message.channel().is_some() => {
                message.write_bytes(data);
            }
            message => {
                // Files have no other system messages, except as raw bytes.
                let bytes = message.to_bytes();
                data.push(0xF7);
                write_varlen(data, bytes.len() as u64);
                data.extend(bytes);
            }
        }
    }

    // A track ends with this event, and has no other one.
    write_varlen(data, track.last_tick() - previous);
    MetaEvent::EndOfTrack.write_bytes(data);
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_join_split_tracks_roundtrip() {
        let mut file = MidiFile::new();
        let track0 = file.add_track();
        track0.add_note(0, 480, 0, 60, 100);
        let track1 = file.add_track();
        track1.add_note(0, 480, 1, 64, 90);

        assert!(file.has_split_tracks());
        file.join_tracks();
        assert!(file.has_joined_tracks());
        assert_eq!(file.num_tracks(), 1);

        // Every event should remember which original track it came from.
        for event in file.track(0).unwrap().events() {
            let ch = event.channel().unwrap();
            assert_eq!(file.get_split_track(event), ch as usize);
        }

        file.split_tracks();
        assert!(file.has_split_tracks());
        assert_eq!(file.num_tracks(), 2);
        assert_eq!(file.track(0).unwrap().events()[0].channel(), Some(0));
        assert_eq!(file.track(1).unwrap().events()[0].channel(), Some(1));
    }

    #[test]
    fn test_split_tracks_by_channel_does_not_drop_other_tracks() {
        // Regression test: split_tracks_by_channel used to only read
        // tracks[0] and silently discard every other track.
        let mut file = MidiFile::new();
        let track0 = file.add_track();
        track0.add_note(0, 480, 0, 60, 100);
        let track1 = file.add_track();
        track1.add_note(0, 480, 1, 64, 90);

        file.split_tracks_by_channel();

        let has_channel = |ch: u8| {
            file.tracks()
                .iter()
                .any(|t| t.events().iter().any(|e| e.channel() == Some(ch)))
        };
        assert!(has_channel(0), "channel 0 note from track 0 was dropped");
        assert!(has_channel(1), "channel 1 note from track 1 was dropped");
    }

    #[test]
    fn test_merge_and_extract_clear_dangling_links() {
        // Regression test: merge()/extract_channel() used to clone events
        // (including their linked_event index) into a differently indexed
        // Vec, leaving linked_event pointing at the wrong (or out of bounds)
        // event.
        let mut track = MidiTrack::new();
        track.add_note(0, 480, 0, 60, 100);
        track.link_note_events();
        assert!(track.events()[0].is_linked());

        let mut merged = MidiTrack::new();
        merged.merge(&track);
        for event in merged.events() {
            assert!(
                !event.is_linked(),
                "merge() must clear stale linked_event indices"
            );
        }

        let extracted = track.extract_channel(0);
        for event in extracted.events() {
            assert!(
                !event.is_linked(),
                "extract_channel() must clear stale linked_event indices"
            );
        }
    }

    #[test]
    fn test_tick_state_and_conversion() {
        let mut file = MidiFile::new();
        let track = file.add_track();
        track.add_note(0, 480, 0, 60, 100);
        track.add_note(480, 480, 0, 64, 100);

        assert_eq!(file.get_tick_state(), TickState::Absolute);
        file.make_delta_ticks();
        assert_eq!(file.get_tick_state(), TickState::Delta);
        file.make_absolute_ticks();
        assert_eq!(file.get_tick_state(), TickState::Absolute);
        assert_eq!(file.track(0).unwrap().events()[0].tick(), 0);
    }

    #[test]
    fn test_add_tracks_remove_empties_and_count_as_type1() {
        let mut file = MidiFile::new();
        file.add_tracks(3);
        assert_eq!(file.num_tracks(), 3);

        file.track_mut(0).unwrap().add_note(0, 480, 0, 60, 100);
        file.track_mut(1).unwrap().add_note(0, 480, 1, 64, 100);
        // track 2 stays empty

        assert_eq!(file.get_track_count_as_type1(), 3); // tempo track + ch0 + ch1

        file.remove_empties();
        assert_eq!(file.num_tracks(), 2);
    }

    #[test]
    fn test_merge_two_tracks() {
        let mut file = MidiFile::new();
        file.add_tracks(3);
        file.track_mut(0).unwrap().add_note(0, 480, 0, 60, 100);
        file.track_mut(1).unwrap().add_note(0, 480, 1, 64, 100);
        file.track_mut(2).unwrap().add_note(0, 480, 2, 67, 100);

        file.merge_two_tracks(0, 2).unwrap();

        assert_eq!(file.num_tracks(), 2);
        let channels: Vec<u8> = file
            .track(0)
            .unwrap()
            .events()
            .iter()
            .filter_map(|e| e.channel())
            .collect();
        assert!(channels.contains(&0));
        assert!(channels.contains(&2));
        // The untouched track (originally index 1) is still present.
        assert!(
            file.track(1)
                .unwrap()
                .events()
                .iter()
                .any(|e| e.channel() == Some(1))
        );
    }

    #[test]
    fn test_set_millisecond_ticks() {
        let mut file = MidiFile::new();
        file.set_ticks_per_quarter(480);
        let track = file.add_track();
        track.add_tempo(0, 120.0); // 500,000 us/quarter -> 500 ticks/quarter for 1ms ticks
        track.add_note(0, 480, 0, 60, 100); // originally exactly one quarter note

        file.set_millisecond_ticks();

        assert_eq!(file.ticks_per_quarter(), 500);
        // A quarter note at 120 BPM lasts 500ms, so the rescaled duration
        // should land at tick 500 (i.e. 500ms).
        let note_off_tick = file
            .track(0)
            .unwrap()
            .events()
            .iter()
            .find(|e| e.is_note_off())
            .unwrap()
            .tick();
        assert_eq!(note_off_tick, 500);
    }

    #[test]
    fn test_get_file_duration_in_quarters() {
        let mut file = MidiFile::new();
        file.set_ticks_per_quarter(480);
        let track = file.add_track();
        track.add_note(0, 480, 0, 60, 100);
        track.add_note(480, 960, 0, 64, 100); // ends at tick 1440

        assert!((file.get_file_duration_in_quarters() - 3.0).abs() < 0.0001);
    }

    #[test]
    fn test_midi_file_creation() {
        let file = MidiFile::new();
        assert_eq!(file.format(), MidiFormat::MultiTrack);
        assert_eq!(file.ticks_per_quarter(), 480);
        assert_eq!(file.num_tracks(), 0);
    }

    #[test]
    fn test_midi_file_add_track() {
        let mut file = MidiFile::new();
        let track = file.add_track();
        track.set_name("Piano");
        track.add_note(0, 480, 0, 60, 100);

        assert_eq!(file.num_tracks(), 1);
        assert_eq!(file.track(0).unwrap().name(), Some("Piano"));
    }

    #[test]
    fn test_midi_file_roundtrip() {
        let mut file = MidiFile::new();
        file.set_ticks_per_quarter(960);

        let track = file.add_track();
        track.add_tempo(0, 120.0);
        track.add_note(0, 480, 0, 60, 100);
        track.add_note(480, 480, 0, 64, 100);
        track.add_note(960, 480, 0, 67, 100);
        track.add_end_of_track();

        let bytes = file.to_bytes();
        let parsed = MidiFile::from_bytes(&bytes).unwrap();

        assert_eq!(parsed.format(), file.format());
        assert_eq!(parsed.ticks_per_quarter(), file.ticks_per_quarter());
        assert_eq!(parsed.num_tracks(), file.num_tracks());
    }

    #[test]
    fn test_smpte_division_parsing() {
        // 25 fps, 40 subframes: top byte 0xE7 == -25 as i8, bottom byte 0x28 == 40.
        // Effective ticks-per-quarter = 25 * 40 = 1000 (matches upstream midifile's
        // frames_per_second * subframes convention). Before the fix this fell
        // through to the raw signed bit pattern (0xE728 = 59176) instead.
        let mut header = Vec::new();
        header.extend(b"MThd");
        header.extend(&6u32.to_be_bytes());
        header.extend(&0u16.to_be_bytes()); // format 0
        header.extend(&0u16.to_be_bytes()); // 0 tracks
        header.extend(&[0xE7, 0x28]); // SMPTE division: -25 fps, 40 subframes

        let parsed = MidiFile::from_bytes(&header).unwrap();
        assert_eq!(parsed.ticks_per_quarter(), 1000);
    }

    #[test]
    fn test_time_conversion() {
        let mut file = MidiFile::new();
        file.set_ticks_per_quarter(480);

        let track = file.add_track();
        track.add_tempo(0, 90.0); // 60/90 = 0.6667 seconds per beat

        // At 90 BPM with 480 tpq:
        // 1 beat = 60/90 seconds = 480 ticks
        // So 1 tick = (60/90)/480 seconds

        let seconds = file.ticks_to_seconds(480);
        assert!((seconds - 60.0 / 90.0).abs() < 0.001);

        let ticks = file.seconds_to_ticks(60.0 / 90.0 * 2.0);
        assert!(
            (ticks as i64 - 960).abs() <= 1,
            "expected ~960 ticks, got {ticks}"
        );
    }

    #[test]
    fn test_time_conversion_with_tempo_change() {
        // Regression test for the bug where build_time_map computed tempo_events
        // but never stored them, so tick->seconds conversion silently ignored
        // every real tempo event and always assumed 120 BPM.
        let mut file = MidiFile::new();
        file.set_ticks_per_quarter(480);

        let track = file.add_track();
        track.add_tempo(0, 60.0); // 1 second per beat for the first 480 ticks
        track.add_tempo(480, 120.0); // then 0.5 seconds per beat

        // First beat at 60 BPM takes 1.0s.
        let seconds_at_480 = file.ticks_to_seconds(480);
        assert!(
            (seconds_at_480 - 1.0).abs() < 0.001,
            "expected ~1.0s at tick 480, got {seconds_at_480}"
        );

        // Second beat at 120 BPM takes another 0.5s, landing at 1.5s total.
        let seconds_at_960 = file.ticks_to_seconds(960);
        assert!(
            (seconds_at_960 - 1.5).abs() < 0.001,
            "expected ~1.5s at tick 960, got {seconds_at_960}"
        );
    }

    /// Returns a file with one track with the given data.
    fn file_with_track(track: &[u8]) -> Vec<u8> {
        let mut data = b"MThd\0\0\0\x06\0\0\0\x01\x01\xE0MTrk".to_vec();
        data.extend((track.len() as u32).to_be_bytes());
        data.extend(track);
        data
    }

    fn messages(file: &MidiFile) -> Vec<(u64, MidiMessage)> {
        let events = file.tracks()[0].events().iter();
        events.map(|e| (e.tick(), e.message().clone())).collect()
    }

    fn end_of_track(tick: u64) -> (u64, MidiMessage) {
        (tick, MidiMessage::Meta(MetaEvent::EndOfTrack))
    }

    #[test]
    fn test_sysex_and_system_messages_roundtrip() {
        let mut file = MidiFile::new();
        let track = file.add_track();
        let sysex = MidiMessage::SysEx(vec![1, 2, 3]);
        track.add_event(MidiEvent::new(10, sysex.clone()));
        track.add_event(MidiEvent::new(20, MidiMessage::TimingClock));
        track.add_event(MidiEvent::new(30, MidiMessage::SongPosition(300)));

        let bytes = file.to_bytes();
        assert_eq!(bytes[22..30], [10, 0xF0, 4, 1, 2, 3, 0xF7, 10]);
        assert_eq!(
            messages(&MidiFile::from_bytes(&bytes).unwrap()),
            [
                (10, sysex),
                (20, MidiMessage::TimingClock),
                (30, MidiMessage::SongPosition(300)),
                end_of_track(30)
            ]
        );
    }

    #[test]
    fn test_sysex_in_several_parts() {
        let file = file_with_track(&[5, 0xF0, 2, 1, 2, 9, 0xF7, 1, 3, 9, 0xF7, 2, 4, 0xF7]);
        assert_eq!(
            messages(&MidiFile::from_bytes(&file).unwrap()),
            [(5, MidiMessage::SysEx(vec![1, 2, 3, 4]))]
        );
    }

    #[test]
    fn test_malformed_files_do_not_panic() {
        for track in [
            &[0, 0xF0, 50, 1][..],
            &[0, 0xF0],
            &[0, 0xF0, 0xFF, 0xFF, 0xFF, 0x7F],
            &[0, 0xFF],
            &[0, 0xFF, 1, 5, 0],
            &[0, 0x90, 1],
            &[0, 1, 1],
            &[0, 0xF5],
        ] {
            assert!(MidiFile::from_bytes(&file_with_track(track)).is_err());
        }
        // No resolution
        let mut data = file_with_track(&[]);
        data[12..14].fill(0);
        assert!(MidiFile::from_bytes(&data).is_err());
        // The header claims to be longer than the file.
        let mut data = file_with_track(&[]);
        data[4] = 0x7F;
        assert_eq!(MidiFile::from_bytes(&data).unwrap().num_tracks(), 0);

        let mut file = MidiFile::from_bytes(&file_with_track(&[0, 0x9F, 0xFF, 1])).unwrap();
        file.link_note_events();
    }

    #[test]
    fn test_unknown_chunks_are_skipped() {
        let mut data = file_with_track(&[0, 0x90, 1, 1]);
        data.splice(14..14, *b"XFIH\0\0\0\x01a");
        assert_eq!(MidiFile::from_bytes(&data).unwrap().tracks()[0].len(), 1);
    }

    #[test]
    fn test_writing_does_not_depend_on_tick_state() {
        let mut file = MidiFile::new();
        let track = file.add_track();
        track.add_tempo(0, 60.0);
        track.add_note(100, 100, 0, 60, 100);
        track.add_note(300, 100, 0, 61, 100);
        let (bytes, seconds) = (file.to_bytes(), file.total_seconds());
        file.make_delta_ticks();
        assert_eq!(file.to_bytes(), bytes);
        assert_eq!(file.total_seconds(), seconds);
        file.update_seconds();
        let last = file.tracks()[0].events().last().unwrap();
        assert_eq!(last.seconds(), Some(seconds));
    }

    #[test]
    fn test_tracks_are_written_with_name_and_one_end() {
        let mut file = MidiFile::new();
        let track = file.add_track();
        track.set_name("Piano");
        track.add_end_of_track();
        track.add_note(0, 10, 0, 60, 100);
        let mut parsed = MidiFile::from_bytes(&file.to_bytes()).unwrap();
        assert_eq!(parsed.tracks()[0].name(), Some("Piano"));
        let events = messages(&parsed);
        assert_eq!(events.len(), 4);
        assert_eq!(events[3], end_of_track(10));

        parsed.track_mut(0).unwrap().set_name("Organ");
        let parsed = MidiFile::from_bytes(&parsed.to_bytes()).unwrap();
        assert_eq!(parsed.tracks()[0].name(), Some("Organ"));
        assert_eq!(parsed.tracks()[0].len(), 4);
    }

    #[test]
    fn test_split_restores_names_and_empty_tracks() {
        let mut file = MidiFile::new();
        file.add_track().set_name("First");
        file.add_track().add_note(0, 10, 0, 60, 100);
        file.add_track();
        file.join_tracks();
        file.split_tracks();
        assert_eq!(file.num_tracks(), 3);
        assert_eq!(file.tracks()[0].name(), Some("First"));
        assert_eq!(file.tracks()[1].len(), 2);
    }

    #[test]
    fn test_split_by_channel_keeps_sysex() {
        let mut file = MidiFile::new();
        let sysex = MidiMessage::SysEx(vec![1]);
        file.add_track().add_event(MidiEvent::new(0, sysex.clone()));
        file.split_tracks_by_channel();
        assert_eq!(messages(&file), [(0, sysex)]);
    }

    #[test]
    fn test_set_millisecond_ticks_with_tempo_changes() {
        let mut file = MidiFile::new();
        let track = file.add_track();
        track.add_tempo(0, 120.0);
        track.add_tempo(480, 60.0);
        track.add_note(960, 480, 0, 60, 100);
        assert_eq!(file.total_seconds(), 2.5);
        file.set_millisecond_ticks();
        assert_eq!(file.total_ticks(), 2500);
        assert!((file.total_seconds() - 2.5).abs() < 1e-9);
    }

    #[test]
    fn test_tempo_events_invalidate_the_time_map() {
        let mut file = MidiFile::new();
        file.add_track();
        assert_eq!(file.ticks_to_seconds(480), 0.5);
        file.add_meta_event(0, 0, MetaEvent::Tempo(1_000_000))
            .unwrap();
        assert_eq!(file.ticks_to_seconds(480), 1.0);
    }
}
