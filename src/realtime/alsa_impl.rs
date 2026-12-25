//! ALSA sequencer implementation for Linux

use std::ffi::CString;
use std::os::fd::AsRawFd;
use std::os::unix::net::UnixStream;
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};
use std::thread::{self, JoinHandle};

use alsa::Direction;
use alsa::poll::{Descriptors, pollfd};
use alsa::seq::{
    Addr, ClientIter, EventType, MidiEvent, PortCap, PortInfo, PortIter, PortSubscribe, PortType,
    Seq,
};

use super::RtMidiError;
use super::incoming::Receiver;
use super::port::{Api, MidiPort, Target};

/// The API that this backend uses
pub const API: Api = Api::Alsa;

/// Capabilities of ports that send to an input
const READABLE: PortCap = PortCap::READ.union(PortCap::SUBS_READ);

/// Capabilities of ports that an output sends to
const WRITABLE: PortCap = PortCap::WRITE.union(PortCap::SUBS_WRITE);

/// Longest piece of a system exclusive message to send as one event
const MAX_EVENT_LEN: u32 = 256;

/// Get available MIDI input ports
pub fn input_ports() -> Vec<MidiPort> {
    ports(READABLE)
}

/// Get available MIDI output ports
pub fn output_ports() -> Vec<MidiPort> {
    ports(WRITABLE)
}

fn ports(capability: PortCap) -> Vec<MidiPort> {
    // Without a sequencer there are no ports either.
    let Ok(seq) = Seq::open(None, None, true) else {
        return Vec::new();
    };
    find_ports(&seq, capability)
        .into_iter()
        .enumerate()
        .map(|(i, (_, name))| MidiPort::new(i, name, API))
        .collect()
}

/// Returns address and name of the ports of other programs and of devices.
fn find_ports(seq: &Seq, capability: PortCap) -> Vec<(Addr, String)> {
    let types = PortType::MIDI_GENERIC | PortType::SYNTH | PortType::APPLICATION;
    let mut found = Vec::new();
    for client in ClientIter::new(seq) {
        // The system client has timer and announcement ports only.
        if client.get_client() == Addr::system_timer().client {
            continue;
        }
        for port in PortIter::new(seq, client.get_client()) {
            let capabilities = port.get_capability();
            if port.get_type().intersects(types)
                && capabilities.contains(capability)
                && !capabilities.contains(PortCap::NO_EXPORT)
            {
                let addr = port.addr();
                // Names alone are often the same, as for two equal devices.
                let name = format!(
                    "{}:{} {}:{}",
                    client.get_name().unwrap_or_default(),
                    port.get_name().unwrap_or_default(),
                    addr.client,
                    addr.port
                );
                found.push((addr, name));
            }
        }
    }
    found
}

/// Returns a function that turns an ALSA error into one of this crate.
fn error(action: &'static str) -> impl Fn(alsa::Error) -> RtMidiError {
    move |e| RtMidiError::DriverError(format!("Failed to {action}: {e}"))
}

/// Returns a name for ALSA, up to the first zero.
fn c_name(name: &str) -> CString {
    let name = name.split('\0').next().unwrap_or_default();
    CString::new(name).unwrap_or_default()
}

/// A sequencer client with one port
struct Port {
    seq: Seq,
    id: i32,
}

impl Port {
    /// Creates a client with a port that others see as one with the given
    /// capability, and connects the port to `target`, which has the opposite
    /// one.
    fn open(
        client_name: &str,
        target: Target,
        port_name: &str,
        capability: PortCap,
        nonblocking: bool,
    ) -> Result<Self, RtMidiError> {
        let seq = Seq::open(None, None, nonblocking).map_err(error("open sequencer"))?;
        seq.set_client_name(&c_name(client_name))
            .map_err(error("name client"))?;

        let is_input = capability == WRITABLE;
        let peer = match target {
            Target::Port(index) => {
                let opposite = if is_input { READABLE } else { WRITABLE };
                let ports = find_ports(&seq, opposite);
                let port = ports.get(index).ok_or(RtMidiError::InvalidPort(index))?;
                Some(port.0)
            }
            Target::Virtual => None,
        };

        let id = seq
            .create_simple_port(
                &c_name(port_name),
                capability,
                PortType::MIDI_GENERIC | PortType::APPLICATION,
            )
            .map_err(error("create port"))?;

        if let Some(peer) = peer {
            let own = Addr {
                client: seq.client_id().map_err(error("get client"))?,
                port: id,
            };
            let (sender, dest) = if is_input { (peer, own) } else { (own, peer) };
            let subscription = PortSubscribe::empty().map_err(error("connect port"))?;
            subscription.set_sender(sender);
            subscription.set_dest(dest);
            seq.subscribe_port(&subscription)
                .map_err(error("connect port"))?;
        }
        Ok(Self { seq, id })
    }

    fn set_client_name(&self, name: &str) -> Result<(), RtMidiError> {
        self.seq
            .set_client_name(&c_name(name))
            .map_err(error("rename client"))
    }

    fn set_name(&self, name: &str) -> Result<(), RtMidiError> {
        let rename = || {
            let client = self.seq.client_id()?;
            let mut info: PortInfo = self.seq.get_any_port_info(Addr {
                client,
                port: self.id,
            })?;
            info.set_name(&c_name(name));
            self.seq.set_port_info(self.id, &mut info)
        };
        rename().map_err(error("rename port"))
    }
}

/// ALSA MIDI input handler
pub struct Input {
    port: Arc<Mutex<Port>>,
    /// Wakes up the thread, which ends when this is closed
    stop: Option<UnixStream>,
    thread: Option<JoinHandle<()>>,
}

impl Input {
    /// Open a MIDI input port. The size of buffers does not apply here.
    pub fn open(
        client_name: &str,
        target: Target,
        port_name: &str,
        receiver: Receiver,
        _buffers: (usize, usize),
    ) -> Result<Self, RtMidiError> {
        let port = Port::open(client_name, target, port_name, WRITABLE, true)?;
        let port = Arc::new(Mutex::new(port));
        let (stop, stopped) =
            UnixStream::pair().map_err(|e| RtMidiError::SystemError(e.to_string()))?;
        let shared = Arc::clone(&port);
        let thread = thread::Builder::new()
            .name("mkmidi input".to_string())
            .spawn(move || run(&shared, &stopped, receiver))
            .map_err(|e| RtMidiError::ThreadError(e.to_string()))?;
        Ok(Self {
            port,
            stop: Some(stop),
            thread: Some(thread),
        })
    }

    /// Rename the sequencer client
    pub fn set_client_name(&mut self, name: &str) -> Result<(), RtMidiError> {
        lock(&self.port).set_client_name(name)
    }

    /// Rename the port
    pub fn set_port_name(&mut self, name: &str) -> Result<(), RtMidiError> {
        lock(&self.port).set_name(name)
    }
}

impl Drop for Input {
    fn drop(&mut self) {
        self.stop = None;
        // A callback, which runs in the thread, may be what closes the port.
        if let Some(thread) = self.thread.take()
            && thread.thread().id() != thread::current().id()
        {
            let _ = thread.join();
        }
    }
}

fn lock(port: &Mutex<Port>) -> MutexGuard<'_, Port> {
    port.lock().unwrap_or_else(PoisonError::into_inner)
}

/// Receives events until the other end of `stopped` is closed.
fn run(port: &Mutex<Port>, stopped: &UnixStream, mut receiver: Receiver) {
    if let Err(e) = receive_events(port, stopped, &mut receiver) {
        receiver.warn(&format!("input stopped: {e}"));
    }
}

fn receive_events(
    port: &Mutex<Port>,
    stopped: &UnixStream,
    receiver: &mut Receiver,
) -> alsa::Result<()> {
    let decoder = MidiEvent::new(0)?;
    decoder.enable_running_status(false);

    let mut descriptors = vec![pollfd {
        fd: stopped.as_raw_fd(),
        events: libc::POLLIN,
        revents: 0,
    }];
    descriptors.extend((&lock(port).seq, Some(Direction::Capture)).get()?);

    let mut data = Vec::new();
    loop {
        match alsa::poll::poll(&mut descriptors, -1) {
            Err(e) if e.errno() != libc::EINTR => return Err(e),
            _ => {}
        }
        if descriptors[0].revents != 0 {
            return Ok(());
        }

        // The port must not be locked while a callback runs, so take all
        // events first.
        let overrun = read_events(&lock(port).seq, &decoder, &mut data)?;
        receiver.receive(&data);
        data.clear();
        if overrun {
            receiver.warn("sequencer input overrun, some messages are lost");
        }
    }
}

/// Appends the data of all pending events to `data`. Returns whether events
/// were lost before.
fn read_events(seq: &Seq, decoder: &MidiEvent, data: &mut Vec<u8>) -> alsa::Result<bool> {
    let mut input = seq.input();
    let mut overrun = false;
    loop {
        match input.event_input() {
            Ok(event) if event.get_type() == EventType::Sysex => {
                data.extend_from_slice(event.get_ext().unwrap_or_default());
            }
            Ok(mut event) => {
                // Events that are no MIDI messages fail, such as those about
                // connections. An event is several messages at most, as for
                // 14 bit controllers.
                let mut bytes = [0; 16];
                if let Ok(len) = decoder.decode(&mut bytes, &mut event) {
                    data.extend_from_slice(&bytes[..len]);
                }
            }
            Err(e) => match e.errno() {
                libc::EAGAIN => return Ok(overrun),
                libc::ENOSPC => overrun = true,
                // An event of a type that the bindings don't know
                libc::ENOTSUP | libc::EINTR => {}
                _ => return Err(e),
            },
        }
    }
}

/// ALSA MIDI output handler
pub struct Output(Port);

impl Output {
    /// Open a MIDI output port
    pub fn open(client_name: &str, target: Target, port_name: &str) -> Result<Self, RtMidiError> {
        Port::open(client_name, target, port_name, READABLE, false).map(Self)
    }

    /// Rename the sequencer client
    pub fn set_client_name(&mut self, name: &str) -> Result<(), RtMidiError> {
        self.0.set_client_name(name)
    }

    /// Rename the port
    pub fn set_port_name(&mut self, name: &str) -> Result<(), RtMidiError> {
        self.0.set_name(name)
    }

    /// Send a MIDI message
    pub fn send(&mut self, message: &[u8]) -> Result<(), RtMidiError> {
        let Self(port) = self;
        let mut encoder = MidiEvent::new(MAX_EVENT_LEN).map_err(error("create encoder"))?;
        let mut rest = message;
        while !rest.is_empty() {
            let (len, event) = encoder.encode(rest).map_err(error("encode message"))?;
            if len == 0 {
                return Err(RtMidiError::InvalidMessage);
            }
            rest = &rest[len..];
            if let Some(mut event) = event {
                event.set_source(port.id);
                event.set_subs();
                event.set_direct();
                port.seq
                    .event_output(&mut event)
                    .map_err(error("send message"))?;
            }
        }
        port.seq
            .drain_output()
            .map_err(error("send message"))
            .map(|_| ())
    }
}
