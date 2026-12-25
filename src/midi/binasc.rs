//! Binasc: MIDI files as text
//!
//! The format of midifile's `binasc` tool. Text is made of words that stand
//! for bytes, and comments from `;`, `#` or `/` to the end of the line:
//!
//! | Word | Meaning |
//! |------|---------|
//! | `4d`, `6` | a byte in hexadecimal |
//! | `'120`, `'-3` | a byte in decimal |
//! | `2'480`, `2u'480` | a number of 1 to 4 bytes, big- or little-endian |
//! | `4'1.5`, `8'1.5` | a floating-point number of 4 or 8 bytes |
//! | `101`, `1001,0000` | a byte in binary |
//! | `"MTrk"`, `+M` | text (`\"` is a quote), a single character |
//! | `v480` | a variable-length value |
//! | `t120` | a tempo in beats per minute, as in a tempo event |
//! | `p0.5` | a pitch bend from -1 to 1, as in a pitch bend message |

use std::fmt::Write;

use super::message::{read_varlen, write_varlen};
use super::{MidiError, gm_instrument_name};

/// Convert Binasc text to the bytes that it stands for, such as a MIDI file
pub fn binasc_to_bytes(text: &str) -> Result<Vec<u8>, MidiError> {
    let mut bytes = Vec::new();
    for (i, line) in text.lines().enumerate() {
        let mut rest = line.trim_start();
        while let Some(first) = rest.chars().next() {
            let (word, end) = match first {
                ';' | '#' | '/' => break,
                '"' => string_word(rest, &mut bytes),
                _ => {
                    let end = rest.find(char::is_whitespace).unwrap_or(rest.len());
                    (parse_word(&rest[..end], &mut bytes), end)
                }
            };
            word.map_err(|message| MidiError::InvalidText {
                line: i + 1,
                word: rest[..end].to_string(),
                message,
            })?;
            rest = rest[end..].trim_start();
        }
    }
    Ok(bytes)
}

/// Parse the string at the start of `text`. Returns its length.
fn string_word(text: &str, bytes: &mut Vec<u8>) -> (Result<(), &'static str>, usize) {
    let mut chars = text.char_indices().skip(1).peekable();
    while let Some((i, c)) = chars.next() {
        match c {
            '"' => return (Ok(()), i + 1),
            '\\' if chars.next_if(|(_, next)| *next == '"').is_some() => bytes.push(b'"'),
            _ => bytes.extend(c.encode_utf8(&mut [0; 4]).as_bytes()),
        }
    }
    (Err("no closing quote"), text.len())
}

fn parse_word(word: &str, bytes: &mut Vec<u8>) -> Result<(), &'static str> {
    let number = |text: &str| {
        text.parse::<f64>()
            .ok()
            .filter(|value| value.is_finite())
            .ok_or("invalid number")
    };
    if let Some(text) = word.strip_prefix('+') {
        // A plus sign alone is a space.
        match text.as_bytes() {
            [] => bytes.push(b' '),
            &[byte] => bytes.push(byte),
            _ => return Err("more than one ASCII character"),
        }
    } else if let Some(text) = word.strip_prefix('v') {
        let value = text.parse::<u32>().map_err(|_| "invalid number")?;
        if value > 0x0FFF_FFFF {
            return Err("too large for a variable-length value");
        }
        write_varlen(bytes, value.into());
    } else if let Some(text) = word.strip_prefix('t') {
        let microseconds = tempo_to_microseconds(number(text)?).ok_or("tempo out of range")?;
        bytes.extend(&microseconds.to_be_bytes()[1..]);
    } else if let Some(text) = word.strip_prefix('p') {
        let value = (8191.5 * (number(text)?.clamp(-1.0, 1.0) + 1.0) + 0.5) as u16;
        bytes.extend([(value & 0x7F) as u8, (value >> 7) as u8]);
    } else if let Some((format, digits)) = word.split_once('\'') {
        decimal_word(format, digits, bytes)?;
    } else if word.len() > 2 || word.contains(',') {
        bytes.push(binary_word(word)?);
    } else {
        // `from_str_radix` would take a sign as well.
        let is_hex = word.bytes().all(|b| b.is_ascii_hexdigit());
        let byte = u8::from_str_radix(word, 16).ok().filter(|_| is_hex);
        bytes.push(byte.ok_or("not a hexadecimal byte")?);
    }
    Ok(())
}

fn decimal_word(format: &str, digits: &str, bytes: &mut Vec<u8>) -> Result<(), &'static str> {
    let little_endian = format.contains('u');
    let size = match format.replacen('u', "", 1).as_str() {
        "" => None,
        "1" => Some(1),
        "2" => Some(2),
        "3" => Some(3),
        "4" => Some(4),
        "8" => Some(8),
        _ => return Err("invalid number of bytes"),
    };

    let mut data = if digits.contains('.') {
        let value: f64 = digits.parse().map_err(|_| "invalid number")?;
        match size {
            None | Some(4) => (value as f32).to_be_bytes().to_vec(),
            Some(8) => value.to_be_bytes().to_vec(),
            _ => return Err("floating-point numbers have 4 or 8 bytes"),
        }
    } else {
        let value: i64 = digits.parse().map_err(|_| "invalid number")?;
        let size = size.unwrap_or(1);
        if size == 8 {
            return Err("whole numbers have 1 to 4 bytes");
        }
        let limit = 1i64 << (8 * size);
        if !(-limit / 2..limit).contains(&value) {
            return Err("number out of range");
        }
        value.to_be_bytes()[8 - size..].to_vec()
    };
    if little_endian {
        data.reverse();
    }
    bytes.extend(data);
    Ok(())
}

fn binary_word(word: &str) -> Result<u8, &'static str> {
    let bits = |digits: &str, max: usize| {
        if digits.is_empty() || digits.len() > max || digits.bytes().any(|b| b != b'0' && b != b'1')
        {
            return Err("not a hexadecimal or binary byte");
        }
        Ok(digits.bytes().fold(0, |bits, b| bits << 1 | (b - b'0')))
    };
    match word.split_once(',') {
        Some((high, low)) => Ok(bits(high, 4)? << 4 | bits(low, 4)?),
        None => bits(word, 8),
    }
}

/// The value of a tempo event, if it has room for this tempo
fn tempo_to_microseconds(bpm: f64) -> Option<u32> {
    let microseconds = (60_000_000.0 / bpm).round();
    (1.0..=16_777_215.0)
        .contains(&microseconds)
        .then_some(microseconds as u32)
}

/// Write the bytes of a MIDI file as Binasc text, with one event per line.
/// `binasc_to_bytes` gives the same bytes again. With `comments`, each line
/// says what it stands for.
pub fn bytes_to_binasc(data: &[u8], comments: bool) -> Result<String, MidiError> {
    if data.len() < 14 || &data[..4] != b"MThd" {
        return Err(MidiError::InvalidHeader);
    }
    let mut writer = Writer {
        text: String::new(),
        comments,
    };
    let mut rest = data;
    let mut track = 0;
    while rest.len() >= 8 {
        let size = u32::from_be_bytes([rest[4], rest[5], rest[6], rest[7]]);
        let (header, body) = rest.split_at(8);
        let chunk = body.get(..size as usize).ok_or(MidiError::UnexpectedEof)?;
        rest = &body[chunk.len()..];

        if &header[..4] == b"MTrk" {
            if comments {
                let _ = write!(writer.text, "\n;;; TRACK {track} {:-<34}\n", "");
            }
            track += 1;
        }
        writer.string(&header[..4]);
        writer.end_line("chunk");
        let _ = write!(writer.text, "4'{size}");
        writer.end_line("bytes in this chunk");

        match &header[..4] {
            b"MThd" => writer.header(chunk)?,
            b"MTrk" => writer.track(chunk)?,
            _ => {
                writer.hex(chunk);
                writer.end_line("unknown chunk");
            }
        }
    }
    if !rest.is_empty() {
        writer.hex(rest);
        writer.end_line("extra bytes");
    }
    Ok(writer.text)
}

struct Writer {
    text: String,
    comments: bool,
}

impl Writer {
    fn end_line(&mut self, comment: &str) {
        if self.comments {
            self.text.push_str("\t; ");
            self.text.push_str(comment);
        }
        self.text.push('\n');
    }

    /// Start a new word
    fn space(&mut self) {
        if !self.text.is_empty() && !self.text.ends_with(['\n', '\t', ' ']) {
            self.text.push(' ');
        }
    }

    fn hex(&mut self, bytes: &[u8]) {
        for byte in bytes {
            self.space();
            let _ = write!(self.text, "{byte:02x}");
        }
    }

    fn decimal(&mut self, bytes: &[u8]) {
        for byte in bytes {
            self.space();
            let _ = write!(self.text, "'{byte}");
        }
    }

    /// Write text in quotes, and what cannot be there in hexadecimal
    fn string(&mut self, bytes: &[u8]) {
        let mut open = false;
        for chunk in bytes.utf8_chunks() {
            let mut chars = chunk.valid().chars().peekable();
            while let Some(c) = chars.next() {
                // A backslash before a quote would escape it.
                let plain = match c {
                    '\\' => chars
                        .peek()
                        .is_some_and(|next| *next != '"' && !next.is_control()),
                    _ => !c.is_control() && !matches!(c, '\u{2028}' | '\u{2029}'),
                };
                if plain != open {
                    if plain {
                        self.space();
                    }
                    self.text.push('"');
                    open = plain;
                }
                match c {
                    '"' => self.text.push_str("\\\""),
                    _ if plain => self.text.push(c),
                    _ => self.hex(c.encode_utf8(&mut [0; 4]).as_bytes()),
                }
            }
            if !chunk.invalid().is_empty() {
                if std::mem::take(&mut open) {
                    self.text.push('"');
                }
                self.hex(chunk.invalid());
            }
        }
        if open {
            self.text.push('"');
        }
    }

    /// Write the variable-length value at the start of `data`, and return it
    /// with what follows
    fn varlen<'a>(&mut self, data: &'a [u8]) -> Result<(usize, &'a [u8]), MidiError> {
        let (value, len) = read_varlen(data).ok_or(MidiError::InvalidVarLen)?;
        let (bytes, rest) = data.split_at(len);
        let mut shortest = Vec::new();
        write_varlen(&mut shortest, value.into());
        if shortest == bytes {
            self.space();
            let _ = write!(self.text, "v{value}");
        } else {
            self.hex(bytes);
        }
        Ok((value as usize, rest))
    }

    fn header(&mut self, chunk: &[u8]) -> Result<(), MidiError> {
        let [f0, f1, n0, n1, d0, d1, extra @ ..] = chunk else {
            return Err(MidiError::InvalidHeader);
        };
        let _ = write!(self.text, "2'{}", u16::from_be_bytes([*f0, *f1]));
        self.end_line("format");
        let _ = write!(self.text, "2'{}", u16::from_be_bytes([*n0, *n1]));
        self.end_line("number of tracks");
        if d0 & 0x80 != 0 {
            let _ = write!(self.text, "'{} '{d1}", *d0 as i8);
            self.end_line("SMPTE frames per second, ticks per frame");
        } else {
            let _ = write!(self.text, "2'{}", u16::from_be_bytes([*d0, *d1]));
            self.end_line("ticks per quarter note");
        }
        if !extra.is_empty() {
            self.hex(extra);
            self.end_line("unknown header bytes");
        }
        Ok(())
    }

    fn track(&mut self, chunk: &[u8]) -> Result<(), MidiError> {
        let mut rest = chunk;
        let mut running_status = None;
        while !rest.is_empty() {
            (_, rest) = self.varlen(rest)?;
            self.text.push('\t');
            let &first = rest.first().ok_or(MidiError::UnexpectedEof)?;
            let status = if first & 0x80 != 0 {
                rest = &rest[1..];
                self.hex(&[first]);
                first
            } else {
                running_status.ok_or(MidiError::InvalidRunningStatus)?
            };
            running_status = (status < 0xF0).then_some(status);

            match status {
                0xFF => rest = self.meta_event(rest)?,
                0xF0 | 0xF7 => {
                    let (size, body) = self.varlen(rest)?;
                    let data = body.get(..size).ok_or(MidiError::UnexpectedEof)?;
                    rest = &body[size..];
                    self.hex(data);
                    self.end_line("system exclusive");
                }
                0xF1.. => return Err(MidiError::InvalidStatus(status)),
                _ => {
                    let size = if matches!(status & 0xF0, 0xC0 | 0xD0) {
                        1
                    } else {
                        2
                    };
                    let data = rest.get(..size).ok_or(MidiError::UnexpectedEof)?;
                    rest = &rest[size..];
                    self.decimal(data);
                    let comment = channel_comment(status, data);
                    self.end_line(&comment);
                }
            }
        }
        Ok(())
    }

    fn meta_event<'a>(&mut self, data: &'a [u8]) -> Result<&'a [u8], MidiError> {
        let (&type_, rest) = data.split_first().ok_or(MidiError::UnexpectedEof)?;
        self.hex(&[type_]);
        let (size, body) = self.varlen(rest)?;
        let data = body.get(..size).ok_or(MidiError::UnexpectedEof)?;

        let comment = match type_ {
            0x00 => "sequence number",
            0x01 => "text",
            0x02 => "copyright notice",
            0x03 => "track name",
            0x04 => "instrument name",
            0x05 => "lyric",
            0x06 => "marker",
            0x07 => "cue point",
            0x08 => "program name",
            0x09 => "device name",
            0x20 => "MIDI channel prefix",
            0x21 => "MIDI port",
            0x2F => "end of track",
            0x51 => "tempo",
            0x54 => "SMPTE offset",
            0x58 => "time signature",
            0x59 => "key signature",
            0x7F => "sequencer specific",
            _ => "meta event",
        };
        match (type_, data) {
            (0x01..=0x09, _) => self.string(data),
            (0x00, &[high, low]) => {
                let _ = write!(self.text, " 2'{}", u16::from_be_bytes([high, low]));
            }
            (0x51, &[a, b, c]) => match tempo_word(u32::from_be_bytes([0, a, b, c])) {
                Some(word) => {
                    self.space();
                    self.text.push_str(&word);
                }
                None => self.hex(data),
            },
            (0x59, &[sharps, minor]) => {
                let _ = write!(self.text, " '{} '{minor}", sharps as i8);
            }
            (0x20 | 0x21 | 0x54 | 0x58, _) => self.decimal(data),
            _ => self.hex(data),
        }
        self.end_line(comment);
        Ok(&body[size..])
    }
}

/// The shortest tempo word that gives exactly this value
fn tempo_word(microseconds: u32) -> Option<String> {
    let bpm = 60_000_000.0 / f64::from(microseconds);
    (0..=9)
        .map(|digits| format!("{bpm:.digits$}"))
        .find(|text| text.parse().ok().and_then(tempo_to_microseconds) == Some(microseconds))
        .map(|text| format!("t{text}"))
}

fn channel_comment(status: u8, data: &[u8]) -> String {
    const NAMES: [&str; 12] = [
        "C", "C#", "D", "D#", "E", "F", "F#", "G", "G#", "A", "A#", "B",
    ];
    let key = || {
        let name = NAMES[usize::from(data[0] % 12)];
        format!("{name}{}", i16::from(data[0] / 12) - 1)
    };
    match status & 0xF0 {
        0x90 if data[1] > 0 => format!("note-on {}", key()),
        0x80 | 0x90 => format!("note-off {}", key()),
        0xA0 => format!("after-touch {}", key()),
        0xB0 => "controller".to_string(),
        0xC0 => format!("patch change ({})", gm_instrument_name(data[0])),
        0xD0 => "channel pressure".to_string(),
        _ => "pitch bend".to_string(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::midi::{MetaEvent, MidiEvent, MidiFile, MidiMessage};

    #[test]
    fn test_words() {
        for (text, bytes) in [
            ("4d 6 FF", vec![0x4D, 6, 0xFF]),
            ("'120 '-3 1'255", vec![120, 253, 255]),
            ("2'480 2u'480 3'1 4'-2", {
                vec![1, 0xE0, 0xE0, 1, 0, 0, 1, 255, 255, 255, 254]
            }),
            ("'1.5 4u'1.5", vec![0x3F, 0xC0, 0, 0, 0, 0, 0xC0, 0x3F]),
            ("8'1.5", vec![0x3F, 0xF8, 0, 0, 0, 0, 0, 0]),
            ("101 10010000 1001,0011 1,1", vec![5, 0x90, 0x93, 0x11]),
            (r#""MTrk" "a\"b;" +M + "#, b"MTrka\"b;M ".to_vec()),
            ("v0 v127 v128 v480", vec![0, 0x7F, 0x81, 0, 0x83, 0x60]),
            ("t120", vec![0x07, 0xA1, 0x20]),
            ("p-1 p0 p1", vec![0, 0, 0, 0x40, 0x7F, 0x7F]),
            ("1 ; 2\n# 3\n/ 4\r\n\t5", vec![1, 5]),
            ("", vec![]),
        ] {
            assert_eq!(binasc_to_bytes(text).unwrap(), bytes, "{text}");
        }
    }

    #[test]
    fn test_errors_name_the_line_and_word() {
        for word in [
            "xy",
            "+5x",
            "é",
            "102",
            "123456789",
            "11111,0",
            ",1",
            "'256",
            "'-129",
            "'",
            "5'1",
            "8'1",
            "2'1.5",
            "3'99999999",
            "v",
            "v-1",
            "v999999999",
            "t0",
            "t",
            "tx",
            "p",
            "pnan",
            "\"open",
        ] {
            match binasc_to_bytes(&format!("4d\n00 {word}")) {
                Err(MidiError::InvalidText { line, word: w, .. }) => {
                    assert_eq!((line, w.as_str()), (2, word));
                }
                result => panic!("{word}: {result:?}"),
            }
        }
    }

    fn sample() -> MidiFile {
        let mut file = MidiFile::new();
        let track = file.add_track();
        track.add_track_name(0, "Say \"hi\"\n; ü \\");
        track.add_event(MidiEvent::new(
            0,
            MidiMessage::Meta(MetaEvent::Tempo(500_001)),
        ));
        track.add_time_signature(0, 6, 8);
        track.add_key_signature(0, -3, true);
        track.add_program_change(0, 0, 40);
        track.add_note(0, 480, 0, 60, 100);
        track.add_pitch_bend(10, 0, 8192);
        track.add_event(MidiEvent::new(
            20,
            MidiMessage::SysEx(vec![0x7E, 0x7F, 9, 1]),
        ));
        file
    }

    #[test]
    fn test_files_round_trip() {
        let bytes = sample().to_bytes();
        for comments in [false, true] {
            let text = bytes_to_binasc(&bytes, comments).unwrap();
            assert_eq!(binasc_to_bytes(&text).unwrap(), bytes, "{text}");
        }
        let text = sample().to_binasc(true).unwrap();
        assert_eq!(
            MidiFile::from_binasc(&text).unwrap().to_bytes(),
            sample().to_bytes()
        );
        for part in [
            "note-on C4",
            "ff 59 v2 '-3 '1",
            "patch change (Violin)",
            "2'480",
        ] {
            assert!(text.contains(part), "{part} in {text}");
        }
    }

    #[test]
    fn test_unusual_files_round_trip() {
        // Extra header bytes, SMPTE time, running status, a longer delta time
        // than needed, a zero tempo, text that is not UTF-8, an unknown chunk
        // and extra bytes at the end
        let mut bytes = b"MThd\0\0\0\x07\0\0\0\x01\xE7\x28\x05".to_vec();
        bytes.extend(b"Junk\0\0\0\x02\x01\x02");
        let track = [
            &[0x80, 0x00, 0x90, 60, 64, 0x10, 60, 0][..],
            &[0, 0xFF, 0x51, 3, 0, 0, 0],
            &[0, 0xFF, 1, 5, b'a', 0xFF, b'\\', b'"', b'\\'],
            &[0, 0xFF, 0x2F, 0],
        ]
        .concat();
        bytes.extend(b"MTrk");
        bytes.extend((track.len() as u32).to_be_bytes());
        bytes.extend(track);
        bytes.extend([1, 2, 3]);

        for comments in [false, true] {
            let text = bytes_to_binasc(&bytes, comments).unwrap();
            assert_eq!(binasc_to_bytes(&text).unwrap(), bytes, "{text}");
        }
    }

    #[test]
    fn test_all_tempos_round_trip() {
        for microseconds in (1..=16_777_215).step_by(997) {
            let word = tempo_word(microseconds).unwrap_or_else(|| panic!("{microseconds}"));
            let bytes = binasc_to_bytes(&word).unwrap();
            assert_eq!(bytes, microseconds.to_be_bytes()[1..], "{word}");
        }
        assert_eq!(tempo_word(500_000).as_deref(), Some("t120"));
    }

    #[test]
    fn test_damaged_files_do_not_panic() {
        let bytes = sample().to_bytes();
        for len in 0..bytes.len() {
            assert!(bytes_to_binasc(&bytes[..len], true).is_err() || len < bytes.len());
        }
        for i in 0..bytes.len() {
            for value in [0x00, 0x7F, 0x80, 0xF5, 0xFF] {
                let mut damaged = bytes.clone();
                damaged[i] = value;
                if let Ok(text) = bytes_to_binasc(&damaged, true) {
                    assert_eq!(binasc_to_bytes(&text).unwrap(), damaged);
                }
            }
        }
    }
}
