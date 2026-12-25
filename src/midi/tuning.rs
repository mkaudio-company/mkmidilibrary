//! MIDI Tuning Standard (MTS) messages
//!
//! Tunings are given in fractional semitones, where 69.0 is A4 at 440 Hz.
//! `frequency_to_semitones` converts frequencies in Hz.

use super::message::MidiMessage;

/// Non-real-time universal SysEx, for messages that a device stores
const NON_REAL_TIME: u8 = 0x7E;
/// Real-time universal SysEx, for messages that also change sounding notes
const REAL_TIME: u8 = 0x7F;
/// The sub-ID of the MIDI Tuning Standard
const TUNING: u8 = 0x08;

/// Builds the SysEx messages of the MIDI Tuning Standard
///
/// ```
/// use mkmidilibrary::midi::MidiTuning;
///
/// // Quarter-comma meantone for all channels, in cents from equal temperament
/// let cents = [
///     10.3, -13.7, 3.4, 20.5, -3.4, 13.7, -10.3, 6.8, -17.1, 0.0, 17.1, -6.8,
/// ];
/// let message = MidiTuning::new().scale_octave(0xFFFF, &cents);
/// assert_eq!(message.to_bytes().len(), 33);
/// ```
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct MidiTuning {
    device: u8,
}

impl Default for MidiTuning {
    fn default() -> Self {
        Self::new()
    }
}

impl MidiTuning {
    /// Messages for all devices
    pub fn new() -> Self {
        Self::for_device(0x7F)
    }

    /// Messages for the device with this ID (0-126; 127 means all)
    pub fn for_device(device: u8) -> Self {
        Self {
            device: device & 0x7F,
        }
    }

    /// Ask a device to send the tuning of `program` as a bulk dump
    pub fn bulk_dump_request(&self, program: u8) -> MidiMessage {
        MidiMessage::SysEx(vec![
            NON_REAL_TIME,
            self.device,
            TUNING,
            0x00,
            program & 0x7F,
        ])
    }

    /// Store the pitch of all 128 keys as the tuning `program`. The name has
    /// up to 16 ASCII characters; others are replaced by `?`.
    pub fn bulk_dump(&self, program: u8, name: &str, pitches: &[f64; 128]) -> MidiMessage {
        let mut data = vec![NON_REAL_TIME, self.device, TUNING, 0x01, program & 0x7F];
        let name = name.chars().map(|c| match c {
            ' '..='~' => c as u8,
            _ => b'?',
        });
        data.extend(name.chain(std::iter::repeat(b' ')).take(16));
        for &pitch in pitches {
            data.extend(encode_pitch(pitch));
        }
        let checksum = data.iter().fold(0, |sum, byte| sum ^ byte) & 0x7F;
        data.push(checksum);
        MidiMessage::SysEx(data)
    }

    /// Change the pitch of single keys, `(key, pitch)`, in the tuning
    /// `program`, also for notes that are sounding. One message has room for
    /// 127 keys, so more of them give several messages.
    pub fn note_changes(&self, program: u8, changes: &[(u8, f64)]) -> Vec<MidiMessage> {
        changes
            .chunks(0x7F)
            .map(|changes| {
                let mut data = vec![
                    REAL_TIME,
                    self.device,
                    TUNING,
                    0x02,
                    program & 0x7F,
                    changes.len() as u8,
                ];
                for &(key, pitch) in changes {
                    data.push(key & 0x7F);
                    data.extend(encode_pitch(pitch));
                }
                MidiMessage::SysEx(data)
            })
            .collect()
    }

    /// Tune the 12 pitch classes, from C up, in every octave. `cents` are the
    /// differences from equal temperament, from -100 to 100, in steps of
    /// about 0.012. Bit 0 of `channels` stands for channel 1.
    pub fn scale_octave(&self, channels: u16, cents: &[f64; 12]) -> MidiMessage {
        let mut data = self.scale_octave_header(0x09, channels);
        for cents in cents {
            let value = (cents * 81.92 + 8192.0).round().clamp(0.0, 16383.0) as u16;
            data.extend([(value >> 7) as u8, (value & 0x7F) as u8]);
        }
        MidiMessage::SysEx(data)
    }

    /// Like `scale_octave`, but in whole cents from -64 to 63, for devices
    /// that know only the shorter message
    pub fn scale_octave_coarse(&self, channels: u16, cents: &[f64; 12]) -> MidiMessage {
        let mut data = self.scale_octave_header(0x08, channels);
        data.extend(
            cents
                .iter()
                .map(|cents| (cents.round() + 64.0).clamp(0.0, 127.0) as u8),
        );
        MidiMessage::SysEx(data)
    }

    fn scale_octave_header(&self, format: u8, channels: u16) -> Vec<u8> {
        vec![
            REAL_TIME,
            self.device,
            TUNING,
            format,
            (channels >> 14) as u8,
            (channels >> 7 & 0x7F) as u8,
            (channels & 0x7F) as u8,
        ]
    }
}

/// A pitch as a key number and a 14-bit fraction of a semitone
fn encode_pitch(pitch: f64) -> [u8; 3] {
    // The largest value means "no change".
    const MAX: f64 = (128 * 16384 - 2) as f64;
    let value = (pitch * 16384.0).round().clamp(0.0, MAX) as u32;
    [
        (value >> 14) as u8,
        (value >> 7 & 0x7F) as u8,
        (value & 0x7F) as u8,
    ]
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::midi::frequency_to_semitones;

    fn data(message: &MidiMessage) -> &[u8] {
        match message {
            MidiMessage::SysEx(data) => data,
            _ => panic!("not a SysEx message"),
        }
    }

    #[test]
    fn test_encode_pitch_matches_the_standard() {
        // Examples from the MIDI Tuning Standard
        for (frequency, bytes) in [
            (8.1758, [0x00, 0x00, 0x00]),
            (261.6256, [0x3C, 0x00, 0x00]),
            (440.0, [0x45, 0x00, 0x00]),
        ] {
            assert_eq!(encode_pitch(frequency_to_semitones(frequency)), bytes);
        }
        assert_eq!(encode_pitch(60.5), [60, 64, 0]);
        assert_eq!(encode_pitch(60.0 + 1.0 / 16384.0), [60, 0, 1]);
        // The fraction carries over to the next key.
        assert_eq!(encode_pitch(60.99999), [61, 0, 0]);
        assert_eq!(encode_pitch(-1.0), [0, 0, 0]);
        assert_eq!(encode_pitch(200.0), [0x7F, 0x7F, 0x7E]);
        assert_eq!(encode_pitch(f64::NAN), [0, 0, 0]);
    }

    #[test]
    fn test_bulk_dump() {
        let pitches = std::array::from_fn(|key| key as f64);
        let message = MidiTuning::for_device(5).bulk_dump(3, "Équal", &pitches);
        let data = data(&message);
        assert_eq!(data.len(), 5 + 16 + 3 * 128 + 1);
        assert_eq!(data[..5], [0x7E, 5, 0x08, 0x01, 3]);
        assert_eq!(&data[5..21], b"?qual           ");
        assert_eq!(data[21 + 3 * 69..][..3], [69, 0, 0]);
        // All bytes with the checksum cancel out.
        assert_eq!(data.iter().fold(0, |sum, byte| sum ^ byte), 0);
        assert!(data.iter().all(|byte| *byte < 0x80));
    }

    #[test]
    fn test_note_changes() {
        let messages = MidiTuning::new().note_changes(1, &[(60, 60.5), (61, 61.0)]);
        assert_eq!(messages.len(), 1);
        assert_eq!(
            data(&messages[0]),
            [0x7F, 0x7F, 8, 2, 1, 2, 60, 60, 64, 0, 61, 61, 0, 0]
        );

        let all: Vec<(u8, f64)> = (0..128).map(|key| (key, 60.0)).collect();
        let messages = MidiTuning::new().note_changes(0, &all);
        assert_eq!(messages.len(), 2);
        assert_eq!(data(&messages[1])[5], 1);
        assert!(MidiTuning::new().note_changes(0, &[]).is_empty());
    }

    #[test]
    fn test_scale_octave() {
        let mut cents = [0.0; 12];
        cents[0] = -100.0;
        cents[1] = 100.0;
        cents[2] = 50.0;
        // Channels 1, 8 and 16
        let message = MidiTuning::new().scale_octave(0x8081, &cents);
        assert_eq!(data(&message)[..7], [0x7F, 0x7F, 8, 9, 2, 1, 1]);
        assert_eq!(data(&message)[7..15], [0, 0, 0x7F, 0x7F, 0x60, 0, 0x40, 0]);

        let message = MidiTuning::new().scale_octave_coarse(0xFFFF, &cents);
        assert_eq!(data(&message)[3..11], [8, 3, 0x7F, 0x7F, 0, 127, 114, 64]);
        assert_eq!(data(&message).len(), 19);
    }

    #[test]
    fn test_messages_survive_a_file() {
        use crate::midi::{MidiEvent, MidiFile};

        let message = MidiTuning::new().scale_octave(1, &[1.0; 12]);
        let mut file = MidiFile::new();
        file.add_track()
            .add_event(MidiEvent::new(0, message.clone()));
        let read = MidiFile::from_bytes(&file.to_bytes()).unwrap();
        assert_eq!(read.tracks()[0].events()[0].message(), &message);
    }
}
