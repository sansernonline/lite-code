//! What a file may be attached as, and which part of a long text is sent (FR-CTX-09). No disk and
//! no database here.
use std::collections::{HashMap, HashSet};

pub const MAX_BYTES: u64 = 20 * 1024 * 1024;
/// Of its text: UTF-16 has 2 bytes for a Thai letter, UTF-8 has 3.
pub const MAX_TEXT_BYTES: u64 = MAX_BYTES / 2 * 3;
/// Of an image as base64.
pub const MAX_BASE64_BYTES: u64 = MAX_BYTES.div_ceil(3) * 4;
// A picture's cost depends on the provider and its size; this is about the most one is charged.
pub const IMAGE_TOKENS: i64 = 1600;
// Small enough for a few to fit a small window, large enough to keep a paragraph together.
const CHUNK_CHARS: usize = 1500;
const GAP: &str = "\n[…]\n";

#[derive(Debug, PartialEq, Eq)]
pub enum Content {
    Text(String),
    Image(&'static str),
}

/// `None`: not a kind that can be sent (FR-CTX-09: text and images).
pub fn content_of(bytes: &[u8]) -> Option<Content> {
    if let Some(mime) = image_mime(bytes) {
        return Some(Content::Image(mime));
    }
    // A PDF can be all ASCII and still is not text.
    if bytes.starts_with(b"%PDF") {
        return None;
    }
    let text = match bytes {
        [0xff, 0xfe, rest @ ..] => utf16(rest, u16::from_le_bytes)?,
        [0xfe, 0xff, rest @ ..] => utf16(rest, u16::from_be_bytes)?,
        [0xef, 0xbb, 0xbf, rest @ ..] => String::from_utf8(rest.to_vec()).ok()?,
        _ => String::from_utf8(bytes.to_vec()).ok()?,
    };
    let is_binary = text
        .chars()
        .any(|c| c.is_control() && !matches!(c, '\t' | '\n' | '\r' | '\x0c' | '\x1b'));
    (!is_binary).then_some(Content::Text(text))
}

fn image_mime(bytes: &[u8]) -> Option<&'static str> {
    match bytes {
        [0x89, b'P', b'N', b'G', ..] => Some("image/png"),
        [0xff, 0xd8, 0xff, ..] => Some("image/jpeg"),
        [b'G', b'I', b'F', b'8', ..] => Some("image/gif"),
        [b'R', b'I', b'F', b'F', _, _, _, _, b'W', b'E', b'B', b'P', ..] => Some("image/webp"),
        _ => None,
    }
}

fn utf16(bytes: &[u8], unit: fn([u8; 2]) -> u16) -> Option<String> {
    let pairs = bytes.chunks_exact(2);
    if !pairs.remainder().is_empty() {
        return None;
    }
    let units: Vec<u16> = pairs.map(|p| unit([p[0], p[1]])).collect();
    String::from_utf16(&units).ok()
}

/// The same estimate the web view counts a context with (`tokensIn`).
pub fn tokens_in(text: &str) -> i64 {
    let (mut ascii, mut other) = (0_i64, 0_i64);
    for c in text.chars() {
        match c.is_ascii() {
            true => ascii += 1,
            false => other += c.len_utf16() as i64,
        }
    }
    (3 * ascii + 8 * other + 11) / 12
}

/// Pieces that put together are the text again, cut at line ends where a line allows.
pub fn chunks(text: &str) -> Vec<&str> {
    let mut found = Vec::new();
    let mut rest = text;
    while let Some((limit, _)) = rest.char_indices().nth(CHUNK_CHARS) {
        let end = rest[..limit].rfind('\n').map_or(limit, |at| at + 1);
        found.push(&rest[..end]);
        rest = &rest[end..];
    }
    if !rest.is_empty() {
        found.push(rest);
    }
    found
}

/// Three letters in a row: Thai puts no spaces between words.
fn grams(text: &str) -> impl Iterator<Item = [char; 3]> + '_ {
    let mut last = [' '; 3];
    text.chars()
        .flat_map(char::to_lowercase)
        .filter_map(move |c| {
            last = [last[1], last[2], c];
            (!last.iter().any(|c| c.is_whitespace())).then_some(last)
        })
}

/// The pieces of `text` that share the most with `question`, up to `max_tokens` and never none, in
/// the order of the document. A gram few pieces have counts for more.
pub fn excerpt(text: &str, question: &str, max_tokens: i64) -> String {
    let pieces = chunks(text);
    let wanted: HashSet<[char; 3]> = grams(question).collect();
    let found: Vec<HashSet<[char; 3]>> = pieces
        .iter()
        .map(|p| grams(p).filter(|g| wanted.contains(g)).collect())
        .collect();
    let mut holders: HashMap<[char; 3], usize> = HashMap::new();
    for gram in found.iter().flatten() {
        *holders.entry(*gram).or_default() += 1;
    }
    let weight = |gram: &[char; 3]| (1.0 + pieces.len() as f64 / holders[gram] as f64).ln();
    let scores: Vec<f64> = found.iter().map(|f| f.iter().map(weight).sum()).collect();
    let mut order: Vec<usize> = (0..pieces.len()).collect();
    // Equal scores keep the document's order, so a question that matches nothing gets its start.
    order.sort_by(|a, b| scores[*b].total_cmp(&scores[*a]));
    let has_match = scores.iter().any(|s| *s > 0.0);
    let mut left = max_tokens;
    let mut chosen = Vec::new();
    for at in order {
        let cost = tokens_in(pieces[at]);
        let is_wanted = scores[at] > 0.0 || !has_match;
        if is_wanted && (cost <= left || chosen.is_empty()) {
            left -= cost;
            chosen.push(at);
        }
    }
    chosen.sort_unstable();
    let mut out = String::new();
    for (n, at) in chosen.iter().enumerate() {
        if *at > 0 && (n == 0 || chosen[n - 1] + 1 != *at) {
            out.push_str(GAP);
        }
        out.push_str(pieces[*at]);
    }
    out
}

#[cfg(test)]
mod tests;
