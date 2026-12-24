//! Real-time MIDI input

use std::sync::Arc;

use super::incoming::Incoming;
use super::platform;
use super::port::{Api, MidiPort, Target};
use super::{MidiInputConfig, RtMidiError};

/// Timestamped MIDI message
#[derive(Debug, Clone)]
pub struct TimestampedMessage {
    /// Timestamp in seconds, relative to the previous message received on
    /// this port (the first message after opening the port reports `0.0`).
    pub timestamp: f64,
    /// MIDI message bytes
    pub data: Vec<u8>,
}

/// Real-time MIDI input
pub struct MidiInput {
    /// Client name
    client_name: String,
    /// Current API
    api: Api,
    /// Configuration
    config: MidiInputConfig,
    /// Size and number of the buffers for device data
    buffers: (usize, usize),
    /// Whether a port is open
    port_open: bool,
    /// Port name (when open)
    port_name: Option<String>,
    /// Callbacks and received messages, shared with the platform backend
    incoming: Arc<Incoming>,
    /// Platform-specific data of an open port, `None` for the dummy API
    platform: Option<platform::Input>,
}

impl MidiInput {
    /// Create a new MIDI input
    pub fn new(client_name: &str) -> Result<Self, RtMidiError> {
        Self::with_api(Api::default(), client_name)
    }

    /// Create a new MIDI input with specific API
    pub fn with_api(api: Api, client_name: &str) -> Result<Self, RtMidiError> {
        Ok(Self {
            client_name: client_name.to_string(),
            api,
            config: MidiInputConfig::default(),
            buffers: (1024, 4),
            port_open: false,
            port_name: None,
            incoming: Arc::default(),
            platform: None,
        })
    }

    /// Create a new MIDI input with a specific incoming-message queue size
    /// limit (see `MidiInputConfig::queue_size`), matching upstream RtMidi's
    /// `RtMidiIn(Api, clientName, queueSizeLimit)` constructor.
    pub fn with_queue_size(
        api: Api,
        client_name: &str,
        queue_size_limit: usize,
    ) -> Result<Self, RtMidiError> {
        let mut input = Self::with_api(api, client_name)?;
        input.config.queue_size = queue_size_limit;
        input.incoming.set_config(input.config.clone());
        Ok(input)
    }

    /// Set size and number of the buffers for system exclusive messages. This
    /// only matters for the Windows Multimedia API, where longer messages
    /// need several buffers, and applies to ports that are opened later.
    pub fn set_buffer_size(&mut self, size: usize, count: usize) {
        self.buffers = (size, count);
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

    /// Get the configuration
    pub fn config(&self) -> &MidiInputConfig {
        &self.config
    }

    /// Set the configuration. Applies immediately, also to an open port.
    pub fn set_config(&mut self, config: MidiInputConfig) {
        self.config = config;
        self.incoming.set_config(self.config.clone());
    }

    /// Get available input ports
    pub fn ports(&self) -> Vec<MidiPort> {
        match self.api {
            Api::Dummy => vec![MidiPort::new(0, "Dummy Input", Api::Dummy)],
            platform::API => platform::input_ports(),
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

    /// Open a MIDI input port
    pub fn open_port(&mut self, port: usize, port_name: &str) -> Result<(), RtMidiError> {
        if self.port_open {
            return Err(RtMidiError::PortAlreadyOpen);
        }

        if port >= self.port_count() {
            return Err(RtMidiError::InvalidPort(port));
        }

        self.open(Target::Port(port), port_name)
    }

    /// Create a virtual input port
    pub fn open_virtual_port(&mut self, port_name: &str) -> Result<(), RtMidiError> {
        if self.port_open {
            return Err(RtMidiError::PortAlreadyOpen);
        }

        self.open(Target::Virtual, port_name)
    }

    fn open(&mut self, target: Target, port_name: &str) -> Result<(), RtMidiError> {
        self.platform = match self.api {
            Api::Dummy => None,
            platform::API => Some(platform::Input::open(
                &self.client_name,
                target,
                port_name,
                self.incoming.receiver(),
                self.buffers,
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

    /// Set a callback for incoming messages. It stays set until it is
    /// cancelled, also when a port is opened or closed.
    pub fn set_callback<F>(&mut self, callback: F)
    where
        F: FnMut(f64, &[u8]) + Send + 'static,
    {
        self.incoming.set_callback(Some(Box::new(callback)));
    }

    /// Cancel the callback and return to queue-based input
    pub fn cancel_callback(&mut self) {
        self.incoming.set_callback(None);
    }

    /// Get a message from the queue (non-blocking). Messages are not queued
    /// while a callback is set, but delivered to the callback instead.
    pub fn get_message(&mut self) -> Option<TimestampedMessage> {
        self.incoming
            .pop()
            .map(|(timestamp, data)| TimestampedMessage { timestamp, data })
    }

    /// Set which message types to ignore. Applies immediately, also to an
    /// open port.
    pub fn ignore_types(&mut self, sysex: bool, timing: bool, active_sensing: bool) {
        self.config.ignore_sysex = sysex;
        self.config.ignore_timing = timing;
        self.config.ignore_active_sensing = active_sensing;
        self.incoming.set_config(self.config.clone());
    }

    /// Register a callback for non-fatal warnings (see
    /// `RtMidiError::Warning`/`DebugWarning`), such as a dropped message when
    /// the polling queue is full.
    pub fn set_error_callback<F>(&mut self, callback: F)
    where
        F: FnMut(&RtMidiError) + Send + 'static,
    {
        self.incoming.set_error_callback(Some(Box::new(callback)));
    }

    /// Remove any registered error callback.
    pub fn cancel_error_callback(&mut self) {
        self.incoming.set_error_callback(None);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// CoreMIDI's virtual-port/dispatch state is process-global; running
    /// several of these tests concurrently (the `cargo test` default) can
    /// make them flaky (a message meant for one test's virtual port arrives
    /// late, or two tests' port enumeration races). Serializing just the
    /// CoreMIDI-touching tests keeps `cargo test`'s default parallel run
    /// deterministic without slowing down the rest of the suite.
    #[cfg(target_os = "macos")]
    static COREMIDI_TEST_LOCK: std::sync::Mutex<()> = std::sync::Mutex::new(());

    #[cfg(target_os = "macos")]
    fn lock_coremidi_tests() -> std::sync::MutexGuard<'static, ()> {
        COREMIDI_TEST_LOCK.lock().unwrap_or_else(|e| e.into_inner())
    }

    #[test]
    fn test_midi_input_creation() {
        let input = MidiInput::new("Test Client");
        assert!(input.is_ok());
    }

    #[test]
    fn test_midi_input_config() {
        let mut input = MidiInput::new("Test").unwrap();
        let config = MidiInputConfig {
            queue_size: 200,
            ignore_timing: false,
            ..Default::default()
        };
        input.set_config(config);
        assert_eq!(input.config().queue_size, 200);
    }

    #[cfg(target_os = "macos")]
    #[test]
    fn test_set_port_name_renames_live_coremidi_port() {
        let _guard = lock_coremidi_tests();
        use super::super::output::MidiOutput;

        let mut input = MidiInput::new("mkmidilibrary-test-input-rename").unwrap();
        let original_name = "mkmidilibrary-test-virtual-port-rename";
        if input.open_virtual_port(original_name).is_err() {
            return;
        }

        let renamed = "mkmidilibrary-test-virtual-port-renamed";
        if input.set_port_name(renamed).is_err() {
            return;
        }
        assert_eq!(input.port_name.as_deref(), Some(renamed));

        // Confirm the rename actually reached CoreMIDI by checking the port
        // is now visible under the new name from another client.
        let output = MidiOutput::new("mkmidilibrary-test-output-rename").unwrap();
        let ports = output.ports();
        assert!(
            ports.iter().any(|p| p.name() == renamed),
            "renamed port not visible under new name"
        );
    }

    #[test]
    fn test_with_queue_size_constructor() {
        let input = MidiInput::with_queue_size(Api::Dummy, "Test", 42).unwrap();
        assert_eq!(input.config().queue_size, 42);
    }

    #[test]
    fn test_ignore_sysex_defaults_true() {
        // Matches upstream RtMidi's default (ignoreFlags(7) ignores sysex,
        // timing, and active sensing by default).
        assert!(MidiInputConfig::default().ignore_sysex);
    }

    #[cfg(target_os = "macos")]
    #[test]
    fn test_coremidi_queue_size_cap_drops_overflow() {
        let _guard = lock_coremidi_tests();
        use super::super::output::MidiOutput;
        use std::time::{Duration, Instant};

        let mut input = MidiInput::new("mkmidilibrary-test-input-queuecap").unwrap();
        input.set_config(MidiInputConfig {
            queue_size: 3,
            ..Default::default()
        });
        let port_name = "mkmidilibrary-test-virtual-port-queuecap";
        if input.open_virtual_port(port_name).is_err() {
            return;
        }

        let mut output = MidiOutput::new("mkmidilibrary-test-output-queuecap").unwrap();
        let ports = output.ports();
        let Some(index) = ports.iter().position(|p| p.name() == port_name) else {
            return;
        };
        if output.open_port(index, "conn").is_err() {
            return;
        }

        // Send more messages than the queue can hold.
        for i in 0..10u8 {
            output.send_note_on(0, 60 + i, 100).unwrap();
        }

        // Give CoreMIDI's dispatch a moment to deliver everything.
        std::thread::sleep(Duration::from_millis(200));

        let mut count = 0;
        let deadline = Instant::now() + Duration::from_secs(1);
        while input.get_message().is_some() {
            count += 1;
            if Instant::now() >= deadline {
                break;
            }
        }

        assert!(
            count <= 3,
            "queue_size cap of 3 should bound delivered messages, got {count}"
        );
    }

    #[cfg(target_os = "macos")]
    #[test]
    fn test_error_callback_fires_on_queue_overflow() {
        let _guard = lock_coremidi_tests();
        use super::super::output::MidiOutput;
        use std::sync::{Arc, Mutex};
        use std::time::{Duration, Instant};

        let mut input = MidiInput::new("mkmidilibrary-test-input-errcb").unwrap();
        input.set_config(MidiInputConfig {
            queue_size: 1,
            ..Default::default()
        });
        let warnings: Arc<Mutex<Vec<String>>> = Arc::new(Mutex::new(Vec::new()));
        let warnings_clone = Arc::clone(&warnings);
        input.set_error_callback(move |err| {
            warnings_clone.lock().unwrap().push(err.to_string());
        });

        let port_name = "mkmidilibrary-test-virtual-port-errcb";
        if input.open_virtual_port(port_name).is_err() {
            return;
        }

        let mut output = MidiOutput::new("mkmidilibrary-test-output-errcb").unwrap();
        let ports = output.ports();
        let Some(index) = ports.iter().position(|p| p.name() == port_name) else {
            return;
        };
        if output.open_port(index, "conn").is_err() {
            return;
        }

        // Keep sending (well beyond the queue_size of 1) until either a
        // warning shows up or we give up after a generous timeout — CoreMIDI
        // delivery between two clients in-process is asynchronous.
        let deadline = Instant::now() + Duration::from_secs(2);
        while warnings.lock().unwrap().is_empty() && Instant::now() < deadline {
            for i in 0..10u8 {
                let _ = output.send_note_on(0, 60 + i, 100);
            }
            std::thread::sleep(Duration::from_millis(50));
        }

        assert!(
            !warnings.lock().unwrap().is_empty(),
            "expected at least one queue-full warning via the error callback"
        );
    }

    // Regression test for the CoreMIDI callback/queue wiring bug: MidiInput
    // used to own an unused shadow queue/callback while the real CoreMIDI
    // backend populated a completely separate one, so neither the polling
    // API nor the callback API ever delivered real messages. This drives a
    // full loopback through the actual CoreMIDI backend (virtual port ->
    // real send -> polling `get_message`) with no external hardware needed.
    #[cfg(target_os = "macos")]
    #[test]
    fn test_coremidi_loopback_get_message() {
        let _guard = lock_coremidi_tests();
        use super::super::output::MidiOutput;
        use std::time::{Duration, Instant};

        let mut input = MidiInput::new("mkmidilibrary-test-input").unwrap();
        let port_name = "mkmidilibrary-test-virtual-port-poll";
        if input.open_virtual_port(port_name).is_err() {
            // CoreMIDI is unavailable in this environment (e.g. sandboxed CI);
            // nothing more we can verify here.
            return;
        }

        let mut output = MidiOutput::new("mkmidilibrary-test-output").unwrap();
        let ports = output.ports();
        let Some(index) = ports.iter().position(|p| p.name() == port_name) else {
            return;
        };
        if output.open_port(index, "conn").is_err() {
            return;
        }

        output.send_note_on(0, 60, 100).unwrap();

        let deadline = Instant::now() + Duration::from_secs(2);
        let mut received = None;
        while Instant::now() < deadline {
            if let Some(msg) = input.get_message() {
                received = Some(msg);
                break;
            }
            std::thread::sleep(Duration::from_millis(10));
        }

        let msg = received.expect("expected a MIDI message via loopback within 2s");
        assert_eq!(msg.data, vec![0x90, 60, 100]);
    }

    #[cfg(target_os = "macos")]
    #[test]
    fn test_coremidi_loopback_callback() {
        let _guard = lock_coremidi_tests();
        use super::super::output::MidiOutput;
        use std::sync::{Arc, Mutex};
        use std::time::{Duration, Instant};

        let mut input = MidiInput::new("mkmidilibrary-test-input-cb").unwrap();
        let port_name = "mkmidilibrary-test-virtual-port-cb";
        if input.open_virtual_port(port_name).is_err() {
            return;
        }

        let received: Arc<Mutex<Vec<Vec<u8>>>> = Arc::new(Mutex::new(Vec::new()));
        let received_clone = Arc::clone(&received);
        input.set_callback(move |_timestamp, data| {
            received_clone.lock().unwrap().push(data.to_vec());
        });

        let mut output = MidiOutput::new("mkmidilibrary-test-output-cb").unwrap();
        let ports = output.ports();
        let Some(index) = ports.iter().position(|p| p.name() == port_name) else {
            return;
        };
        if output.open_port(index, "conn").is_err() {
            return;
        }

        output.send_note_on(1, 64, 90).unwrap();

        let deadline = Instant::now() + Duration::from_secs(2);
        loop {
            if !received.lock().unwrap().is_empty() {
                break;
            }
            if Instant::now() >= deadline {
                panic!("expected a MIDI message via callback loopback within 2s");
            }
            std::thread::sleep(Duration::from_millis(10));
        }

        assert_eq!(received.lock().unwrap()[0], vec![0x91, 64, 90]);
    }

    #[cfg(target_os = "macos")]
    #[test]
    fn test_coremidi_loopback_of_long_sysex_and_joined_messages() {
        let _guard = lock_coremidi_tests();
        use super::super::output::MidiOutput;
        use std::time::{Duration, Instant};

        let mut input = MidiInput::new("mkmidilibrary-test-input-sysex").unwrap();
        input.ignore_types(false, true, true);
        let port_name = "mkmidilibrary-test-virtual-port-sysex";
        if input.open_virtual_port(port_name).is_err() {
            return;
        }
        let mut output = MidiOutput::new("mkmidilibrary-test-output-sysex").unwrap();
        let Some(index) = output.ports().iter().position(|p| p.name() == port_name) else {
            return;
        };
        if output.open_port(index, "conn").is_err() {
            return;
        }

        let mut sysex: Vec<u8> = (0..100_000).map(|i| (i % 128) as u8).collect();
        sysex[0] = 0xF0;
        *sysex.last_mut().unwrap() = 0xF7;
        output.send_message(&sysex).unwrap();
        output.send_message(&[0x90, 60, 100, 0x80, 60, 0]).unwrap();

        let mut received = Vec::new();
        let deadline = Instant::now() + Duration::from_secs(2);
        while received.len() < 3 && Instant::now() < deadline {
            received.extend(input.get_message().map(|message| message.data));
            std::thread::sleep(Duration::from_millis(1));
        }
        assert_eq!(received.len(), 3);
        assert!(received[0] == sysex, "the message has changed");
        assert_eq!(received[1..], [[0x90, 60, 100], [0x80, 60, 0]]);
    }
}
