//! Stand-in for systems without a MIDI backend, where only the dummy API works

use super::RtMidiError;
use super::incoming::Receiver;
use super::port::{Api, MidiPort, Target};

/// No API that a port could be opened with
pub const API: Api = Api::Unspecified;

pub fn input_ports() -> Vec<MidiPort> {
    Vec::new()
}

pub fn output_ports() -> Vec<MidiPort> {
    Vec::new()
}

fn unavailable<T>() -> Result<T, RtMidiError> {
    Err(RtMidiError::DriverError("API not available".to_string()))
}

pub struct Input;

impl Input {
    pub fn open(
        _client_name: &str,
        _target: Target,
        _port_name: &str,
        _receiver: Receiver,
        _buffers: (usize, usize),
    ) -> Result<Self, RtMidiError> {
        unavailable()
    }

    pub fn set_client_name(&mut self, _name: &str) -> Result<(), RtMidiError> {
        unavailable()
    }

    pub fn set_port_name(&mut self, _name: &str) -> Result<(), RtMidiError> {
        unavailable()
    }
}

pub struct Output;

impl Output {
    pub fn open(
        _client_name: &str,
        _target: Target,
        _port_name: &str,
    ) -> Result<Self, RtMidiError> {
        unavailable()
    }

    pub fn set_client_name(&mut self, _name: &str) -> Result<(), RtMidiError> {
        unavailable()
    }

    pub fn set_port_name(&mut self, _name: &str) -> Result<(), RtMidiError> {
        unavailable()
    }

    pub fn send(&mut self, _message: &[u8]) -> Result<(), RtMidiError> {
        unavailable()
    }
}
