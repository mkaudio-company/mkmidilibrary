//! Real-time MIDI output

use super::platform;
use super::port::{Api, MidiPort, Target};
use super::{RtMidiError, RtMidiErrorCallback};

/// Real-time MIDI output
pub struct MidiOutput {
    /// Client name
    client_name: String,
    /// Current API
    api: Api,
    /// Whether a port is open
    port_open: bool,
    /// Port name (when open)
    port_name: Option<String>,
    /// Non-fatal warning callback (see `RtMidiError::Warning`/`DebugWarning`).
    /// Reserved for platform backends that can report asynchronous,
    /// non-fatal conditions (e.g. a device disconnect); `send_message`'s own
    /// failures are reported through its `Result` instead.
    error_callback: Option<RtMidiErrorCallback>,
    /// Platform-specific data of an open port, `None` for the dummy API
    platform: Option<platform::Output>,
}

impl MidiOutput {
    /// Create a new MIDI output
    pub fn new(client_name: &str) -> Result<Self, RtMidiError> {
        Self::with_api(Api::default(), client_name)
    }

    /// Create a new MIDI output with specific API
    pub fn with_api(api: Api, client_name: &str) -> Result<Self, RtMidiError> {
        Ok(Self {
            client_name: client_name.to_string(),
            api,
            port_open: false,
            port_name: None,
            error_callback: None,
            platform: None,
        })
    }

    /// Get the API being used
    pub fn api(&self) -> Api {
        self.api
    }

    /// Get the client name
    pub fn client_name(&self) -> &str {
        &self.client_name
    }

    /// Rename the MIDI client. Renames the live backend immediately if one
    /// exists (i.e. a port is currently open); otherwise takes effect the
    /// next time a port is opened.
    pub fn set_client_name(&mut self, name: &str) -> Result<(), RtMidiError> {
        self.client_name = name.to_string();
        match self.platform {
            Some(ref mut platform) => platform.set_client_name(name),
            None => Ok(()),
        }
    }

    /// Rename the currently open port.
    pub fn set_port_name(&mut self, name: &str) -> Result<(), RtMidiError> {
        if !self.port_open {
            return Err(RtMidiError::PortNotOpen);
        }
        if let Some(ref mut platform) = self.platform {
            platform.set_port_name(name)?;
        }
        self.port_name = Some(name.to_string());
        Ok(())
    }

    /// Register a callback for non-fatal warnings (see
    /// `RtMidiError::Warning`/`DebugWarning`). Reserved for platform
    /// backends that can report asynchronous conditions; today's backends
    /// don't emit any, so this is a forward-compatible no-op sink.
    pub fn set_error_callback<F>(&mut self, callback: F)
    where
        F: FnMut(&RtMidiError) + Send + 'static,
    {
        self.error_callback = Some(Box::new(callback));
    }

    /// Remove any registered error callback.
    pub fn cancel_error_callback(&mut self) {
        self.error_callback = None;
    }

    /// Get available output ports
    pub fn ports(&self) -> Vec<MidiPort> {
        match self.api {
            Api::Dummy => vec![MidiPort::new(0, "Dummy Output", Api::Dummy)],
            platform::API => platform::output_ports(),
            _ => vec![],
        }
    }

    /// Get the number of available ports
    pub fn port_count(&self) -> usize {
        self.ports().len()
    }

    /// Get the name of a specific port
    pub fn port_name(&self, index: usize) -> Option<String> {
        self.ports().get(index).map(|p| p.name().to_string())
    }

    /// Open a MIDI output port
    pub fn open_port(&mut self, port: usize, port_name: &str) -> Result<(), RtMidiError> {
        if self.port_open {
            return Err(RtMidiError::PortAlreadyOpen);
        }

        if port >= self.port_count() {
            return Err(RtMidiError::InvalidPort(port));
        }

        self.open(Target::Port(port), port_name)
    }

    /// Create a virtual output port
    pub fn open_virtual_port(&mut self, port_name: &str) -> Result<(), RtMidiError> {
        if self.port_open {
            return Err(RtMidiError::PortAlreadyOpen);
        }

        self.open(Target::Virtual, port_name)
    }

    fn open(&mut self, target: Target, port_name: &str) -> Result<(), RtMidiError> {
        self.platform = match self.api {
            Api::Dummy => None,
            platform::API => Some(platform::Output::open(
                &self.client_name,
                target,
                port_name,
            )?),
            _ => return Err(RtMidiError::DriverError("API not available".to_string())),
        };
        self.port_open = true;
        self.port_name = Some(port_name.to_string());
        Ok(())
    }

    /// Close the currently open port
    pub fn close_port(&mut self) {
        self.platform = None;
        self.port_open = false;
        self.port_name = None;
    }

    /// Check if a port is open
    pub fn is_port_open(&self) -> bool {
        self.port_open
    }

    /// Send a MIDI message
    pub fn send_message(&mut self, message: &[u8]) -> Result<(), RtMidiError> {
        if !self.port_open {
            return Err(RtMidiError::PortNotOpen);
        }

        if message.is_empty() {
            return Err(RtMidiError::InvalidMessage);
        }

        match self.platform {
            Some(ref mut platform) => platform.send(message),
            None => Ok(()),
        }
    }

    /// Send a note on message
    pub fn send_note_on(&mut self, channel: u8, key: u8, velocity: u8) -> Result<(), RtMidiError> {
        self.send_message(&[0x90 | (channel & 0x0F), key & 0x7F, velocity & 0x7F])
    }

    /// Send a note off message
    pub fn send_note_off(&mut self, channel: u8, key: u8, velocity: u8) -> Result<(), RtMidiError> {
        self.send_message(&[0x80 | (channel & 0x0F), key & 0x7F, velocity & 0x7F])
    }

    /// Send a control change message
    pub fn send_control_change(
        &mut self,
        channel: u8,
        controller: u8,
        value: u8,
    ) -> Result<(), RtMidiError> {
        self.send_message(&[0xB0 | (channel & 0x0F), controller & 0x7F, value & 0x7F])
    }

    /// Send a program change message
    pub fn send_program_change(&mut self, channel: u8, program: u8) -> Result<(), RtMidiError> {
        self.send_message(&[0xC0 | (channel & 0x0F), program & 0x7F])
    }

    /// Send a pitch bend message
    pub fn send_pitch_bend(&mut self, channel: u8, value: u16) -> Result<(), RtMidiError> {
        let value = value & 0x3FFF;
        self.send_message(&[
            0xE0 | (channel & 0x0F),
            (value & 0x7F) as u8,
            (value >> 7) as u8,
        ])
    }

    /// Send all notes off on a channel
    pub fn send_all_notes_off(&mut self, channel: u8) -> Result<(), RtMidiError> {
        self.send_control_change(channel, 123, 0)
    }

    /// Send all sound off on a channel
    pub fn send_all_sound_off(&mut self, channel: u8) -> Result<(), RtMidiError> {
        self.send_control_change(channel, 120, 0)
    }
}

impl Drop for MidiOutput {
    fn drop(&mut self) {
        // Matches upstream RtMidi's ~RtMidiOut() destructor, which only
        // closes the port and does not inject any MIDI data. Silently
        // sending "all notes off" here would be a surprising side effect
        // for anyone porting C++ RtMidi code, and could affect other
        // software/hardware listening on a shared port. Callers who want
        // that behavior can call `send_all_notes_off` explicitly before
        // dropping.
        self.close_port();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_midi_output_creation() {
        let output = MidiOutput::new("Test Client");
        assert!(output.is_ok());
    }

    #[test]
    fn test_midi_output_not_open() {
        let mut output = MidiOutput::new("Test").unwrap();
        let result = output.send_message(&[0x90, 60, 100]);
        assert!(matches!(result, Err(RtMidiError::PortNotOpen)));
    }
}
