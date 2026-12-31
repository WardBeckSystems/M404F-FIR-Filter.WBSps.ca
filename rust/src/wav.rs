// Copyright (c) 2016 Tony Kuzub, contributor and maintainer (i@like.audio). Licensed under the Apache License, Version 2.0 (http://www.apache.org/licenses/LICENSE-2.0). Ward-Beck Systems is a trademark (Ward-Beck.com - Ward-Beck.ca).
//! The M404F's imports: coefficients as text, a WAV (Waveform Audio File Format) file, and the base64 a WAV comes in from the face.
//!
//! Why a separate file: reading files is one job, apart from the convolution (lib.rs).

/// Gives the numbers of `text`: apart by spaces, tabs, commas, semicolons or lines; `#` or `;` to the end of a line
/// is a comment. Why: coefficients come as a column, a row, or a list from a measuring tool.
pub fn parse_text(text: &str) -> Result<Vec<f64>, String> {
    let mut coefficients = Vec::new();
    for line in text.lines() {
        let line = line.split(['#']).next().unwrap_or("");
        for word in line.split(|character: char| character.is_whitespace() || character == ',' || character == ';').filter(|candidate| !candidate.is_empty()) {
            coefficients.push(word.parse::<f64>().map_err(|_| format!("'{word}' is not a number"))?);
            if coefficients.len() > crate::MAXIMUM_TAPS {
                return Err(format!("more than {} coefficients", crate::MAXIMUM_TAPS));
            }
        }
    }
    Ok(coefficients)
}

/// Gives the little-endian integer of `bytes` (1 … 4 bytes). Why: the WAV header and its samples.
fn little_endian(bytes: &[u8]) -> u32 {
    bytes.iter().rev().fold(0u32, |value, byte| (value << 8) | *byte as u32)
}

/// Gives the first channel of a WAV file as coefficients: PCM (Pulse-Code Modulation) 16 / 24 / 32 bit (scaled to ±1) or float 32 / 64.
/// Why: an impulse response is often a WAV file. RF64 and BW64 are the forms of a WAV file that can pass 4 gigabytes; some
/// programs write them for short files too.
pub fn parse_wav(bytes: &[u8]) -> Result<Vec<f64>, String> {
    if bytes.len() < 12 || !matches!(&bytes[0..4], b"RIFF" | b"RF64" | b"BW64") || &bytes[8..12] != b"WAVE" {
        return Err("not a WAV file".into());
    }
    let (mut format, mut data): (Option<(u32, usize, usize)>, Option<&[u8]>) = (None, None);
    let mut long_size = None;
    let mut at = 12;
    while at + 8 <= bytes.len() {
        let id = &bytes[at..at + 4];
        let stated = little_endian(&bytes[at + 4..at + 8]);
        // The largest 32-bit size says that the size is in the `ds64` chunk.
        let stated = if stated == u32::MAX { long_size.unwrap_or(u64::MAX) } else { u64::from(stated) };
        let length = stated.min((bytes.len() - at - 8) as u64) as usize;
        let body = &bytes[at + 8..at + 8 + length];
        if id == b"fmt " && body.len() >= 16 {
            let mut tag = little_endian(&body[0..2]);
            if tag == 0xFFFE && body.len() >= 26 {
                tag = little_endian(&body[24..26]); // the extensible format's sub format
            }
            format = Some((tag, little_endian(&body[2..4]) as usize, little_endian(&body[14..16]) as usize));
        } else if id == b"ds64" && body.len() >= 16 {
            long_size = Some(u64::from(little_endian(&body[8..12])) | u64::from(little_endian(&body[12..16])) << 32);
        } else if id == b"data" {
            data = Some(body);
        }
        at += 8 + length + (length & 1);
    }
    let (tag, channel_count, bits) = format.ok_or("the WAV has no fmt chunk")?;
    let data = data.ok_or("the WAV has no data chunk")?;
    let bytes = bits / 8;
    if channel_count == 0 || !matches!((tag, bits), (1, 16) | (1, 24) | (1, 32) | (3, 32) | (3, 64)) {
        return Err(format!("WAV format {tag}, {bits} bit: PCM 16 / 24 / 32 or float 32 / 64 only"));
    }
    let frame = bytes * channel_count;
    let sample_count = data.len() / frame;
    if sample_count > crate::MAXIMUM_TAPS {
        return Err(format!("the WAV has {sample_count} samples (at most {})", crate::MAXIMUM_TAPS));
    }
    Ok((0..sample_count)
        .map(|sample_index| {
            let sample_bytes = &data[sample_index * frame..sample_index * frame + bytes];
            match (tag, bits) {
                (3, 32) => f32::from_le_bytes([sample_bytes[0], sample_bytes[1], sample_bytes[2], sample_bytes[3]]) as f64,
                (3, _) => f64::from_le_bytes([sample_bytes[0], sample_bytes[1], sample_bytes[2], sample_bytes[3], sample_bytes[4], sample_bytes[5], sample_bytes[6], sample_bytes[7]]),
                _ => {
                    let shift = 32 - bits as u32;
                    ((little_endian(sample_bytes) << shift) as i32 >> shift) as f64 / (1u64 << (bits - 1)) as f64
                }
            }
        })
        .collect())
}

/// Gives the bytes of base64 `text` (the standard alphabet; padding, spaces and a data: URL (Uniform Resource Locator) prefix allowed).
/// Why: the face sends a WAV file inside JSON (JavaScript Object Notation).
pub fn base64(text: &str) -> Result<Vec<u8>, String> {
    let text = text.rsplit_once(',').map_or(text, |(head, rest)| if head.starts_with("data:") { rest } else { text });
    let sextet_of = |character: u8| -> Option<u32> {
        Some(match character {
            b'A'..=b'Z' => character - b'A',
            b'a'..=b'z' => character - b'a' + 26,
            b'0'..=b'9' => character - b'0' + 52,
            b'+' | b'-' => 62,
            b'/' | b'_' => 63,
            _ => return None,
        } as u32)
    };
    let mut bytes = Vec::with_capacity(text.len() * 3 / 4);
    let (mut accumulator, mut bit_count) = (0u32, 0);
    for character in text.bytes().filter(|candidate| !candidate.is_ascii_whitespace() && *candidate != b'=') {
        accumulator = (accumulator << 6) | sextet_of(character).ok_or("wav: not base64")?;
        bit_count += 6;
        if bit_count >= 8 {
            bit_count -= 8;
            bytes.push((accumulator >> bit_count) as u8);
        }
    }
    Ok(bytes)
}

/// Makes a WAV file (PCM `tag` 1 / float 3). Why: the tests.
#[cfg(test)]
pub fn tests_make(tag: u16, channel_count: u16, bits: u16, rate: u32, data: &[u8]) -> Vec<u8> {
    let mut file = Vec::new();
    file.extend_from_slice(b"RIFF");
    file.extend_from_slice(&(36 + data.len() as u32).to_le_bytes());
    file.extend_from_slice(b"WAVEfmt ");
    file.extend_from_slice(&16u32.to_le_bytes());
    file.extend_from_slice(&tag.to_le_bytes());
    file.extend_from_slice(&channel_count.to_le_bytes());
    file.extend_from_slice(&rate.to_le_bytes());
    file.extend_from_slice(&(rate * (bits / 8 * channel_count) as u32).to_le_bytes());
    file.extend_from_slice(&(bits / 8 * channel_count).to_le_bytes());
    file.extend_from_slice(&bits.to_le_bytes());
    file.extend_from_slice(b"data");
    file.extend_from_slice(&(data.len() as u32).to_le_bytes());
    file.extend_from_slice(data);
    file
}

/// Gives the base64 of `bytes`. Why: the tests send a WAV as the face does.
#[cfg(test)]
pub fn tests_base64(bytes: &[u8]) -> String {
    const ALPHABET: &[u8] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
    let mut text = String::new();
    for group in bytes.chunks(3) {
        let bits = (group[0] as u32) << 16 | (*group.get(1).unwrap_or(&0) as u32) << 8 | *group.get(2).unwrap_or(&0) as u32;
        for sextet in 0..4 {
            text.push(if sextet <= group.len() { ALPHABET[(bits >> (18 - 6 * sextet)) as usize & 63] as char } else { '=' });
        }
    }
    text
}
