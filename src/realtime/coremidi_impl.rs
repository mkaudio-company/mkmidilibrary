//! CoreMIDI implementation for macOS

use coremidi::{
    Client, Destination, Destinations, InputPort, OutputPort, PacketBuffer, PacketList, Source,
    Sources, VirtualDestination, VirtualSource,
};

use super::RtMidiError;
use super::incoming::Receiver;
use super::port::{Api, MidiPort, Target};

/// The API that this backend uses
pub const API: Api = Api::CoreMidi;

/// Longest piece of a message to send at once. The length of a packet has 16
/// bits.
const MAX_PACKET_LEN: usize = 32768;

/// Get available MIDI input sources
pub fn input_ports() -> Vec<MidiPort> {
    ports(Sources.into_iter().map(|source| source.display_name()))
}

/// Get available MIDI output destinations
pub fn output_ports() -> Vec<MidiPort> {
    ports(Destinations.into_iter().map(|dest| dest.display_name()))
}

fn ports(names: impl Iterator<Item = Option<String>>) -> Vec<MidiPort> {
    names
        .enumerate()
        .map(|(i, name)| MidiPort::new(i, name.unwrap_or_else(|| format!("Port {i}")), API))
        .collect()
}

/// Returns a function that turns the status of a failed call into an error.
fn error(action: &'static str) -> impl Fn(i32) -> RtMidiError {
    move |status| RtMidiError::DriverError(format!("Failed to {action}: {status}"))
}

/// CoreMIDI input handler
pub struct Input {
    client: Client,
    port: InputEndpoint,
}

enum InputEndpoint {
    Port(InputPort, Source),
    /// Virtual destination: this is the correct CoreMIDI primitive for a
    /// virtual *input* port. Other applications send MIDI data to a virtual
    /// destination via their output port, and CoreMIDI invokes our read
    /// callback here — the same role `Port` plays for a real hardware
    /// source. (A `VirtualSource` is the opposite direction: it lets other
    /// apps' input ports connect to *us* as a source, with no callback of
    /// our own — that's the right primitive for `Output`'s virtual port, not
    /// this one.)
    Virtual(VirtualDestination),
}

impl Input {
    /// Open a MIDI input port. The size of buffers does not apply here.
    pub fn open(
        client_name: &str,
        target: Target,
        port_name: &str,
        mut receiver: Receiver,
        _buffers: (usize, usize),
    ) -> Result<Self, RtMidiError> {
        let client = Client::new(client_name).map_err(error("create MIDI client"))?;
        let handler = move |packets: &PacketList| {
            for packet in packets.iter() {
                receiver.receive(packet.data());
            }
        };
        let port = match target {
            Target::Port(index) => {
                let source = Sources
                    .into_iter()
                    .nth(index)
                    .ok_or(RtMidiError::InvalidPort(index))?;
                let port = client
                    .input_port(port_name, handler)
                    .map_err(error("create input port"))?;
                port.connect_source(&source)
                    .map_err(error("connect to source"))?;
                InputEndpoint::Port(port, source)
            }
            Target::Virtual => InputEndpoint::Virtual(
                client
                    .virtual_destination(port_name, handler)
                    .map_err(error("create virtual destination"))?,
            ),
        };
        Ok(Self { client, port })
    }

    /// Rename the underlying CoreMIDI client
    pub fn set_client_name(&mut self, name: &str) -> Result<(), RtMidiError> {
        self.client
            .set_property_string("name", name)
            .map_err(error("rename client"))
    }

    /// Rename the underlying CoreMIDI port
    pub fn set_port_name(&mut self, name: &str) -> Result<(), RtMidiError> {
        match &self.port {
            InputEndpoint::Port(port, _) => port.set_property_string("name", name),
            InputEndpoint::Virtual(dest) => dest.set_property_string("name", name),
        }
        .map_err(error("rename port"))
    }
}

impl Drop for Input {
    fn drop(&mut self) {
        if let InputEndpoint::Port(port, source) = &self.port {
            let _ = port.disconnect_source(source);
        }
    }
}

/// CoreMIDI output handler
pub struct Output {
    client: Client,
    port: OutputEndpoint,
}

enum OutputEndpoint {
    Port(OutputPort, Destination),
    /// Virtual source: this is the correct CoreMIDI primitive for a virtual
    /// *output* port. It exposes our client as a MIDI source that other
    /// applications' input ports can connect to; we "send" by injecting data
    /// via `VirtualSource::received`.
    Virtual(VirtualSource),
}

impl Output {
    /// Open a MIDI output port
    pub fn open(client_name: &str, target: Target, port_name: &str) -> Result<Self, RtMidiError> {
        let client = Client::new(client_name).map_err(error("create MIDI client"))?;
        let port = match target {
            Target::Port(index) => {
                let destination = Destinations
                    .into_iter()
                    .nth(index)
                    .ok_or(RtMidiError::InvalidPort(index))?;
                let port = client
                    .output_port(port_name)
                    .map_err(error("create output port"))?;
                OutputEndpoint::Port(port, destination)
            }
            Target::Virtual => OutputEndpoint::Virtual(
                client
                    .virtual_source(port_name)
                    .map_err(error("create virtual source"))?,
            ),
        };
        Ok(Self { client, port })
    }

    /// Rename the underlying CoreMIDI client
    pub fn set_client_name(&mut self, name: &str) -> Result<(), RtMidiError> {
        self.client
            .set_property_string("name", name)
            .map_err(error("rename client"))
    }

    /// Rename the underlying CoreMIDI port
    pub fn set_port_name(&mut self, name: &str) -> Result<(), RtMidiError> {
        match &self.port {
            OutputEndpoint::Port(port, _) => port.set_property_string("name", name),
            OutputEndpoint::Virtual(source) => source.set_property_string("name", name),
        }
        .map_err(error("rename port"))
    }

    /// Send a MIDI message
    pub fn send(&mut self, message: &[u8]) -> Result<(), RtMidiError> {
        for piece in message.chunks(MAX_PACKET_LEN) {
            let packets = PacketBuffer::new(0, piece);
            match &self.port {
                OutputEndpoint::Port(port, destination) => port.send(destination, &packets),
                OutputEndpoint::Virtual(source) => source.received(&packets),
            }
            .map_err(error("send message"))?;
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_get_ports() {
        // This test just verifies the functions don't panic
        let inputs = input_ports();
        let outputs = output_ports();
        println!(
            "Found {} input ports and {} output ports",
            inputs.len(),
            outputs.len()
        );
    }
}
