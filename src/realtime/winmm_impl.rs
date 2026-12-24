//! Windows Multimedia API implementation

use std::ffi::c_void;
use std::mem::{size_of, zeroed};
use std::ptr::null_mut;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Mutex, PoisonError};
use std::thread::sleep;
use std::time::Duration;

use winapi::shared::basetsd::DWORD_PTR;
use winapi::shared::minwindef::{DWORD, UINT};
use winapi::um::mmeapi::{
    midiInAddBuffer, midiInClose, midiInGetDevCapsW, midiInGetErrorTextW, midiInGetNumDevs,
    midiInOpen, midiInPrepareHeader, midiInReset, midiInStart, midiInUnprepareHeader, midiOutClose,
    midiOutGetDevCapsW, midiOutGetErrorTextW, midiOutGetNumDevs, midiOutLongMsg, midiOutOpen,
    midiOutPrepareHeader, midiOutShortMsg, midiOutUnprepareHeader,
};
use winapi::um::mmsystem::{
    CALLBACK_FUNCTION, CALLBACK_NULL, HMIDIIN, HMIDIOUT, MIDIERR_BASE, MIDIHDR, MIDIINCAPSW,
    MIDIOUTCAPSW, MM_MIM_DATA, MM_MIM_LONGDATA, MMRESULT, MMSYSERR_NOERROR,
};

use super::RtMidiError;
use super::incoming::{Receiver, message_len};
use super::port::{Api, MidiPort, Target};

/// The API that this backend uses
pub const API: Api = Api::WindowsMm;

/// `MIDIERR_STILLPLAYING`: the driver still uses a buffer.
const STILL_PLAYING: MMRESULT = MIDIERR_BASE + 1;

/// Get available MIDI input ports
pub fn input_ports() -> Vec<MidiPort> {
    ports(unsafe { midiInGetNumDevs() }, |i| unsafe {
        let mut caps: MIDIINCAPSW = zeroed();
        midiInGetDevCapsW(i as usize, &mut caps, size_of::<MIDIINCAPSW>() as UINT);
        caps.szPname
    })
}

/// Get available MIDI output ports
pub fn output_ports() -> Vec<MidiPort> {
    ports(unsafe { midiOutGetNumDevs() }, |i| unsafe {
        let mut caps: MIDIOUTCAPSW = zeroed();
        midiOutGetDevCapsW(i as usize, &mut caps, size_of::<MIDIOUTCAPSW>() as UINT);
        caps.szPname
    })
}

fn ports(count: UINT, name: impl Fn(UINT) -> [u16; 32]) -> Vec<MidiPort> {
    (0..count)
        .map(|i| MidiPort::new(i as usize, from_wide(&name(i)), API))
        .collect()
}

fn from_wide(text: &[u16]) -> String {
    let len = text.iter().position(|&c| c == 0).unwrap_or(text.len());
    String::from_utf16_lossy(&text[..len])
}

type ErrorText = unsafe extern "system" fn(MMRESULT, *mut u16, UINT) -> MMRESULT;

fn check(result: MMRESULT, action: &str, text: ErrorText) -> Result<(), RtMidiError> {
    if result == MMSYSERR_NOERROR {
        return Ok(());
    }
    let mut buffer = [0; 256];
    unsafe { text(result, buffer.as_mut_ptr(), buffer.len() as UINT) };
    Err(RtMidiError::DriverError(format!(
        "Failed to {action}: {}",
        from_wide(&buffer)
    )))
}

fn check_in(result: MMRESULT, action: &str) -> Result<(), RtMidiError> {
    check(result, action, midiInGetErrorTextW)
}

fn check_out(result: MMRESULT, action: &str) -> Result<(), RtMidiError> {
    check(result, action, midiOutGetErrorTextW)
}

fn device(target: Target) -> Result<UINT, RtMidiError> {
    match target {
        Target::Port(index) => UINT::try_from(index).map_err(|_| RtMidiError::InvalidPort(index)),
        Target::Virtual => Err(RtMidiError::VirtualPortError),
    }
}

fn unnamed() -> Result<(), RtMidiError> {
    Err(RtMidiError::DriverError(
        "clients and ports have no names in the Windows Multimedia API".to_string(),
    ))
}

const HEADER_SIZE: UINT = size_of::<MIDIHDR>() as UINT;

/// Memory for a system exclusive message, or a part of one
struct Buffer {
    /// Boxed, as the driver keeps its address
    header: Box<MIDIHDR>,
    _data: Vec<u8>,
}

impl Buffer {
    fn new(mut data: Vec<u8>) -> Self {
        let mut header: Box<MIDIHDR> = Box::new(unsafe { zeroed() });
        header.lpData = data.as_mut_ptr().cast();
        header.dwBufferLength = data.len() as DWORD;
        Self {
            header,
            _data: data,
        }
    }
}

/// What the callback of an input uses
struct InputContext {
    receiver: Mutex<Receiver>,
    /// Set when the port is about to be closed, so that buffers stay with us
    closing: AtomicBool,
}

/// Windows MM MIDI input handler
pub struct Input {
    handle: HMIDIIN,
    buffers: Vec<Buffer>,
    /// From a `Box`, freed after closing the port
    context: *mut InputContext,
}

// The functions of the API can be called from any thread, and the context is
// used under a lock.
unsafe impl Send for Input {}

impl Input {
    /// Open a MIDI input port. `buffers` are size and number of the buffers
    /// for system exclusive messages.
    pub fn open(
        _client_name: &str,
        target: Target,
        _port_name: &str,
        receiver: Receiver,
        (size, count): (usize, usize),
    ) -> Result<Self, RtMidiError> {
        let device = device(target)?;
        let context = Box::into_raw(Box::new(InputContext {
            receiver: Mutex::new(receiver),
            closing: AtomicBool::new(false),
        }));
        let mut handle = null_mut();
        let result = unsafe {
            midiInOpen(
                &mut handle,
                device,
                receive as *const c_void as DWORD_PTR,
                context as DWORD_PTR,
                CALLBACK_FUNCTION,
            )
        };
        if let Err(e) = check_in(result, "open input port") {
            drop(unsafe { Box::from_raw(context) });
            return Err(e);
        }

        // From here on, dropping this closes the port.
        let mut input = Self {
            handle,
            buffers: Vec::new(),
            context,
        };
        for _ in 0..count {
            input.buffers.push(Buffer::new(vec![0; size.max(1)]));
            let header: *mut MIDIHDR = &mut *input.buffers.last_mut().unwrap().header;
            unsafe {
                check_in(
                    midiInPrepareHeader(handle, header, HEADER_SIZE),
                    "prepare input buffer",
                )?;
                check_in(
                    midiInAddBuffer(handle, header, HEADER_SIZE),
                    "add input buffer",
                )?;
            }
        }
        check_in(unsafe { midiInStart(handle) }, "start input")?;
        Ok(input)
    }

    /// Not possible with this API
    pub fn set_client_name(&mut self, _name: &str) -> Result<(), RtMidiError> {
        unnamed()
    }

    /// Not possible with this API
    pub fn set_port_name(&mut self, _name: &str) -> Result<(), RtMidiError> {
        unnamed()
    }
}

impl Drop for Input {
    fn drop(&mut self) {
        unsafe {
            (*self.context).closing.store(true, Ordering::SeqCst);
            // Returns all buffers. The callback may be adding one again right
            // now, then it takes another try.
            midiInReset(self.handle);
            for buffer in &mut self.buffers {
                let header: *mut MIDIHDR = &mut *buffer.header;
                while midiInUnprepareHeader(self.handle, header, HEADER_SIZE) == STILL_PLAYING {
                    sleep(Duration::from_millis(1));
                    midiInReset(self.handle);
                }
            }
            if midiInClose(self.handle) == MMSYSERR_NOERROR {
                drop(Box::from_raw(self.context));
            }
        }
    }
}

/// Called by the system with what an input receives.
unsafe extern "system" fn receive(
    handle: HMIDIIN,
    message: UINT,
    context: DWORD_PTR,
    param1: DWORD_PTR,
    _param2: DWORD_PTR,
) {
    if message != MM_MIM_DATA && message != MM_MIM_LONGDATA {
        return;
    }
    let context = unsafe { &*(context as *const InputContext) };
    let receive = |data: &[u8]| {
        let mut receiver = context
            .receiver
            .lock()
            .unwrap_or_else(PoisonError::into_inner);
        receiver.receive(data);
    };
    if message == MM_MIM_DATA {
        let bytes = (param1 as u32).to_le_bytes();
        receive(&bytes[..message_len(bytes[0])]);
        return;
    }

    let header = param1 as *mut MIDIHDR;
    unsafe {
        let len = (*header).dwBytesRecorded as usize;
        if len > 0 {
            let data: *const u8 = (*header).lpData.cast();
            receive(std::slice::from_raw_parts(data, len));
        }
        if !context.closing.load(Ordering::SeqCst) {
            midiInAddBuffer(handle, header, HEADER_SIZE);
        }
    }
}

/// Windows MM MIDI output handler
pub struct Output(HMIDIOUT);

// The functions of the API can be called from any thread.
unsafe impl Send for Output {}

impl Output {
    /// Open a MIDI output port
    pub fn open(_client_name: &str, target: Target, _port_name: &str) -> Result<Self, RtMidiError> {
        let mut handle = null_mut();
        let result = unsafe { midiOutOpen(&mut handle, device(target)?, 0, 0, CALLBACK_NULL) };
        check_out(result, "open output port")?;
        Ok(Self(handle))
    }

    /// Not possible with this API
    pub fn set_client_name(&mut self, _name: &str) -> Result<(), RtMidiError> {
        unnamed()
    }

    /// Not possible with this API
    pub fn set_port_name(&mut self, _name: &str) -> Result<(), RtMidiError> {
        unnamed()
    }

    /// Send a MIDI message
    pub fn send(&mut self, message: &[u8]) -> Result<(), RtMidiError> {
        if message[0] == 0xF0 {
            return self.send_long(message);
        }
        if message.len() > 3 {
            return Err(RtMidiError::InvalidMessage);
        }
        let mut bytes = [0; 4];
        bytes[..message.len()].copy_from_slice(message);
        check_out(
            unsafe { midiOutShortMsg(self.0, DWORD::from_le_bytes(bytes)) },
            "send message",
        )
    }

    /// Sends a system exclusive message, and waits until that is done.
    fn send_long(&mut self, message: &[u8]) -> Result<(), RtMidiError> {
        let mut buffer = Buffer::new(message.to_vec());
        let header: *mut MIDIHDR = &mut *buffer.header;
        unsafe {
            check_out(
                midiOutPrepareHeader(self.0, header, HEADER_SIZE),
                "prepare message",
            )?;
            let result = midiOutLongMsg(self.0, header, HEADER_SIZE);
            while midiOutUnprepareHeader(self.0, header, HEADER_SIZE) == STILL_PLAYING {
                sleep(Duration::from_millis(1));
            }
            check_out(result, "send message")
        }
    }
}

impl Drop for Output {
    fn drop(&mut self) {
        unsafe { midiOutClose(self.0) };
    }
}
