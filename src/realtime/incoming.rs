//! Handling of received MIDI data, shared by the backends of all platforms

use std::collections::VecDeque;
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};
use std::time::Instant;

use super::{MidiCallback, MidiInputConfig, RtMidiError, RtMidiErrorCallback};

/// Splits a stream of MIDI data into messages.
///
/// A message can arrive in several pieces, and one piece can hold several
/// messages, with running status or with real-time messages in between.
#[derive(Default)]
struct MessageParser {
    /// The incomplete message.
    message: Vec<u8>,
    /// Status that applies to data bytes without a status of their own.
    running_status: Option<u8>,
}

/// Returns the length of messages with the given status, except of system
/// exclusive ones, which have none.
pub(super) fn message_len(status: u8) -> usize {
    match status {
        0xC0..=0xDF | 0xF1 | 0xF3 => 2,
        0x80..=0xEF | 0xF2 => 3,
        _ => 1,
    }
}

impl MessageParser {
    /// Calls `f` for each message that `data` completes.
    fn parse(&mut self, data: &[u8], mut f: impl FnMut(&[u8])) {
        for &byte in data {
            match byte {
                // Real-time messages can be anywhere, also within others.
                0xF8.. => {
                    f(&[byte]);
                    continue;
                }
                0xF7 => {
                    if self.message.first() == Some(&0xF0) {
                        self.message.push(byte);
                        f(&self.message);
                    }
                    self.message.clear();
                    self.running_status = None;
                    continue;
                }
                0x80.. => {
                    self.message.clear();
                    self.running_status = (byte < 0xF0).then_some(byte);
                }
                _ if self.message.is_empty() => match self.running_status {
                    Some(status) => self.message.push(status),
                    None => continue,
                },
                _ => {}
            }
            self.message.push(byte);
            if self.message[0] != 0xF0 && self.message.len() == message_len(self.message[0]) {
                f(&self.message);
                self.message.clear();
            }
        }
    }
}

/// What a [`MidiInput`](super::MidiInput) shares with its backend.
#[derive(Default)]
pub(super) struct Incoming(Mutex<State>);

#[derive(Default)]
struct State {
    config: MidiInputConfig,
    callback: Slot<MidiCallback>,
    error_callback: Slot<RtMidiErrorCallback>,
    queue: VecDeque<(f64, Vec<u8>)>,
    /// When the previous message was received, which timestamps are relative
    /// to.
    last_message: Option<Instant>,
}

/// A callback, which is taken out while it runs.
struct Slot<T> {
    callback: Option<T>,
    /// Changes when the callback is replaced, also while it runs.
    generation: usize,
}

impl<T> Default for Slot<T> {
    fn default() -> Self {
        Self {
            callback: None,
            generation: 0,
        }
    }
}

impl<T> Slot<T> {
    fn set(&mut self, callback: Option<T>) {
        self.callback = callback;
        self.generation += 1;
    }
}

impl Incoming {
    fn state(&self) -> MutexGuard<'_, State> {
        self.0.lock().unwrap_or_else(PoisonError::into_inner)
    }

    pub fn set_config(&self, config: MidiInputConfig) {
        self.state().config = config;
    }

    pub fn set_callback(&self, callback: Option<MidiCallback>) {
        self.state().callback.set(callback);
    }

    pub fn set_error_callback(&self, callback: Option<RtMidiErrorCallback>) {
        self.state().error_callback.set(callback);
    }

    /// Returns the oldest message in the queue.
    pub fn pop(&self) -> Option<(f64, Vec<u8>)> {
        self.state().queue.pop_front()
    }

    /// Returns a receiver for a port that is about to be opened.
    pub fn receiver(self: &Arc<Self>) -> Receiver {
        let mut state = self.state();
        state.queue.clear();
        state.last_message = None;
        Receiver {
            parser: MessageParser::default(),
            incoming: Arc::clone(self),
        }
    }

    /// Runs the callback in `slot` without holding the lock, as it may use
    /// the input itself. Returns false if there is none.
    fn call<T>(&self, slot: fn(&mut State) -> &mut Slot<T>, f: impl FnOnce(&mut T)) -> bool {
        let mut state = self.state();
        let taken = slot(&mut state);
        let generation = taken.generation;
        let Some(mut callback) = taken.callback.take() else {
            return false;
        };
        drop(state);
        f(&mut callback);
        let mut state = self.state();
        let slot = slot(&mut state);
        if slot.generation == generation {
            slot.callback = Some(callback);
        }
        true
    }

    fn deliver(&self, message: &[u8]) {
        let mut state = self.state();
        let ignored = match message[0] {
            0xF0 => state.config.ignore_sysex,
            // Quarter frames of MIDI time code, and clock
            0xF1 | 0xF8 => state.config.ignore_timing,
            0xFE => state.config.ignore_active_sensing,
            _ => false,
        };
        if ignored {
            return;
        }

        let now = Instant::now();
        let delta = state
            .last_message
            .replace(now)
            .map_or(0.0, |last| now.duration_since(last).as_secs_f64());
        drop(state);
        if self.call(|state| &mut state.callback, |f| f(delta, message)) {
            return;
        }

        let mut state = self.state();
        if state.queue.len() < state.config.queue_size {
            state.queue.push_back((delta, message.to_vec()));
        } else {
            // The new message is dropped, not the oldest, as in RtMidi.
            drop(state);
            self.warn("input queue full, dropping message");
        }
    }

    fn warn(&self, message: &str) {
        let error = RtMidiError::Warning(message.to_string());
        self.call(|state| &mut state.error_callback, |f| f(&error));
    }
}

/// Takes the data that a backend receives from an open port.
pub(super) struct Receiver {
    parser: MessageParser,
    incoming: Arc<Incoming>,
}

impl Receiver {
    /// Passes on all messages that `data` completes.
    pub fn receive(&mut self, data: &[u8]) {
        let Self { parser, incoming } = self;
        parser.parse(data, |message| incoming.deliver(message));
    }

    /// Reports a problem that the input can go on with.
    #[cfg_attr(not(target_os = "linux"), allow(dead_code))]
    pub fn warn(&self, message: &str) {
        self.incoming.warn(message);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn parse(pieces: &[&[u8]]) -> Vec<Vec<u8>> {
        let mut parser = MessageParser::default();
        let mut messages = Vec::new();
        for piece in pieces {
            parser.parse(piece, |message| messages.push(message.to_vec()));
        }
        messages
    }

    #[test]
    fn test_parser_splits_messages() {
        assert_eq!(
            parse(&[&[0x90, 60, 100, 0xC1, 5, 0xE0, 0, 64]]),
            [vec![0x90, 60, 100], vec![0xC1, 5], vec![0xE0, 0, 64]]
        );
        assert_eq!(
            parse(&[&[0xF1, 3, 0xF2, 1, 2, 0xF3, 4, 0xF6]]),
            [vec![0xF1, 3], vec![0xF2, 1, 2], vec![0xF3, 4], vec![0xF6]]
        );
    }

    #[test]
    fn test_parser_applies_running_status() {
        assert_eq!(
            parse(&[&[0x90, 60, 100, 60], &[0, 0xF6, 1, 2]]),
            [vec![0x90, 60, 100], vec![0x90, 60, 0], vec![0xF6]]
        );
    }

    #[test]
    fn test_parser_joins_sysex_around_real_time_messages() {
        assert_eq!(
            parse(&[&[0xF0, 1, 2], &[3, 0xF8, 4], &[0xF7, 5]]),
            [vec![0xF8], vec![0xF0, 1, 2, 3, 4, 0xF7]]
        );
        // Another message ends an incomplete one.
        assert_eq!(parse(&[&[0xF0, 1, 0x80, 1, 2]]), [[0x80, 1, 2]]);
    }

    #[test]
    fn test_config_filters_messages() {
        let incoming = Arc::new(Incoming::default());
        let mut receiver = incoming.receiver();
        let data = [0xF0, 1, 0xF7, 0xF8, 0xF1, 0, 0xFE, 0xFA];
        receiver.receive(&data);
        assert_eq!(incoming.pop().unwrap().1, [0xFA]);
        assert!(incoming.pop().is_none());

        incoming.set_config(MidiInputConfig {
            ignore_sysex: false,
            ignore_timing: false,
            ignore_active_sensing: false,
            queue_size: 4,
        });
        receiver.receive(&data);
        let messages: Vec<_> = std::iter::from_fn(|| incoming.pop()).map(|m| m.1).collect();
        assert_eq!(
            messages,
            [vec![0xF0, 1, 0xF7], vec![0xF8], vec![0xF1, 0], vec![0xFE]]
        );
    }

    #[test]
    fn test_callback_can_change_callbacks() {
        let incoming = Arc::new(Incoming::default());
        let mut receiver = incoming.receiver();
        let shared = Arc::clone(&incoming);
        incoming.set_callback(Some(Box::new(move |_, _| shared.set_callback(None))));
        receiver.receive(&[0x90, 1, 2, 0x90, 3, 4]);
        assert_eq!(incoming.pop().unwrap().1, [0x90, 3, 4]);
    }
}
