//! Decoder and terminal-escape sanitizer for Docker / Podman `/containers/{id}/logs` streams.
//!
//! Without a TTY, the Engine API multiplexes stdout/stderr into 8-byte frames:
//! `[stream_kind (0|1|2), 0, 0, 0, payload_len_be_u32 (4 bytes), payload...]`.
//! With `Tty: true`, raw bytes are returned directly. Both forms are decoded, stripped of ANSI CSI /
//! OSC escape sequences and control characters, and capped at `MAX_LOG_LINES`.

use crate::model::{MAX_LINE_CHARS, MAX_LOG_LINES, clean_bounded};

pub fn decode_logs(bytes: &[u8]) -> Vec<String> {
    let text = if let Some(unframed) = try_unframe_multiplexed(bytes) {
        unframed
    } else {
        String::from_utf8_lossy(bytes).into_owned()
    };
    let mut lines: Vec<String> = text
        .lines()
        .map(|line| sanitize_log_line(line.trim_end_matches('\r')))
        .collect();
    if lines.len() > MAX_LOG_LINES {
        lines.drain(..lines.len() - MAX_LOG_LINES);
    }
    lines
}

fn try_unframe_multiplexed(mut buf: &[u8]) -> Option<String> {
    if buf.is_empty() {
        return Some(String::new());
    }
    let mut out = Vec::with_capacity(buf.len());
    let mut frames = 0_usize;
    while !buf.is_empty() {
        if buf.len() < 8 || buf[0] > 2 || buf[1..4] != [0, 0, 0] {
            return None;
        }
        let len = u32::from_be_bytes([buf[4], buf[5], buf[6], buf[7]]) as usize;
        buf = &buf[8..];
        if buf.len() < len {
            return None;
        }
        out.extend_from_slice(&buf[..len]);
        buf = &buf[len..];
        frames += 1;
    }
    (frames > 0).then(|| String::from_utf8_lossy(&out).into_owned())
}

/// Strips ANSI CSI (`ESC [ ... final`), OSC (`ESC ] ... BEL / ESC \`), and other control bytes so
/// container log output can never inject host terminal sequences (window title, OSC 52 clipboard,
/// cursor movement).
pub fn sanitize_log_line(line: &str) -> String {
    let mut stripped = String::with_capacity(line.len().min(MAX_LINE_CHARS));
    let mut chars = line.chars().peekable();
    while let Some(c) = chars.next() {
        if c == '\x1b' {
            match chars.peek().copied() {
                Some('[') => {
                    chars.next();
                    for ch in chars.by_ref() {
                        if ('@'..='~').contains(&ch) {
                            break;
                        }
                    }
                }
                Some(']') => {
                    chars.next();
                    while let Some(ch) = chars.next() {
                        if ch == '\x07' {
                            break;
                        }
                        if ch == '\x1b' && chars.peek() == Some(&'\\') {
                            chars.next();
                            break;
                        }
                    }
                }
                Some(_) => {
                    chars.next();
                }
                None => {}
            }
        } else if c == '\t' {
            stripped.push(' ');
        } else {
            stripped.push(c);
        }
    }
    clean_bounded(&stripped, MAX_LINE_CHARS)
}
