//! FR-FS-04, 12: before file content goes to a cloud model, mask API keys (the audit redactor),
//! email addresses and 13-digit Thai national ID numbers, and count what was masked by kind.
use super::messages;
use crate::keychain::redact;
use regex::Regex;
use serde::Serialize;
use std::panic::{catch_unwind, AssertUnwindSafe};
use std::sync::LazyLock;

static EMAIL: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r"[A-Za-z0-9._%+-]+@[A-Za-z0-9-]+(?:\.[A-Za-z0-9-]+)*\.[A-Za-z]{2,}").unwrap()
});
/// With or without `-` or space between the 1-4-5-2-1 groups. No checksum test on purpose: a
/// false match only hides 13 digits, a miss sends an ID number out.
static THAI_ID: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r"(?-u:\b)\d[- ]?\d{4}[- ]?\d{5}[- ]?\d{2}[- ]?\d(?-u:\b)").unwrap()
});
const EMAIL_MASK: &str = "[email]";
const THAI_ID_MASK: &str = "[thai-id]";

/// The `redaction_applied` counts (API-SPEC); values themselves are never kept.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct RedactionCounts {
    pub api_key: usize,
    pub email: usize,
    pub thai_national_id: usize,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Masked {
    pub text: String,
    pub counts: RedactionCounts,
}

pub fn mask(text: &str) -> Masked {
    let redacted = redact(text);
    let api_key = hints(&redacted).saturating_sub(hints(text));
    let email = EMAIL.find_iter(&redacted).count();
    let no_email = EMAIL.replace_all(&redacted, EMAIL_MASK);
    let (text, thai_national_id) = mask_thai_ids(&no_email);
    Masked {
        text,
        counts: RedactionCounts {
            api_key,
            email,
            thai_national_id,
        },
    }
}

/// TC-FS-033: if the masker fails, nothing goes to the cloud.
pub fn mask_for_cloud(text: &str, masker: fn(&str) -> Masked) -> Result<Masked, String> {
    catch_unwind(AssertUnwindSafe(|| masker(text))).map_err(|_| messages::MASK_FAILED.to_string())
}

/// `\b` treats `_` as part of a word, so matching runs on a copy with `_` as a space (same byte
/// offsets) and `id_3101700123456` is masked too.
fn mask_thai_ids(text: &str) -> (String, usize) {
    let spaced = text.replace('_', " ");
    let (mut out, mut last, mut count) = (String::with_capacity(text.len()), 0, 0);
    for m in THAI_ID.find_iter(&spaced) {
        out.push_str(&text[last..m.start()]);
        out.push_str(THAI_ID_MASK);
        (last, count) = (m.end(), count + 1);
    }
    out.push_str(&text[last..]);
    (out, count)
}

/// Each secret the redactor masks becomes `…last4` or `[redacted]` (`keychain::secret_hint`).
fn hints(text: &str) -> usize {
    text.matches('…').count() + text.matches("[redacted]").count()
}
