use crate::keychain::Secret;
use reqwest::header::{HeaderMap, HeaderName, HeaderValue};
use url::Url;

const CALLER_HEADERS: [&str; 2] = ["content-type", "accept"];
const MAX_PATH_BYTES: usize = 8192;
const MAX_HEADER_BYTES: usize = 1024;

/// Where one connection's calls go, built from its record. No `Debug`: the headers hold the key.
pub struct Target {
    pub base_url: String,
    pub is_on_device: bool,
    /// The record's fixed headers and its key.
    pub headers: HeaderMap,
    /// Kept to strip the key from an error body that echoes it.
    pub key: Option<Secret>,
}

impl Target {
    /// A runtime's own API sits beside the OpenAI one, not under it.
    pub fn at_origin(&self) -> Option<Self> {
        let url = Url::parse(&self.base_url).ok()?;
        let key = self.key.as_ref().map(|key| key.expose().to_string());
        Some(Self {
            base_url: url.origin().ascii_serialization(),
            is_on_device: self.is_on_device,
            headers: self.headers.clone(),
            key: key.map(Secret::new),
        })
    }
}

/// The final URL, or `None` when the path could leave the stored origin or base path.
pub fn request_url(base_url: &str, path: &str) -> Option<Url> {
    let bare = path.split('?').next()?.to_ascii_lowercase();
    // The URL parser drops tab and newline and reads "\" as "/"; a server may decode "%2f" and "%5c".
    let is_suspect = !path.starts_with('/')
        || path.starts_with("//")
        || path.len() > MAX_PATH_BYTES
        || path.contains(|c: char| c == '\\' || c == '#' || c.is_control())
        || bare.contains("%2f")
        || bare.contains("%5c");
    if is_suspect {
        return None;
    }
    let base = Url::parse(base_url).ok()?;
    let url = Url::parse(&format!("{}{path}", base_url.trim_end_matches('/'))).ok()?;
    let is_under_base = url
        .path()
        .strip_prefix(base.path().trim_end_matches('/'))
        .is_some_and(|rest| rest.starts_with('/'));
    (url.origin() == base.origin() && is_under_base).then_some(url)
}

/// The record's headers win over the caller's, and only a short list of the caller's gets through.
pub fn request_headers<'a>(
    fixed: &HeaderMap,
    caller: impl Iterator<Item = (&'a String, &'a String)>,
) -> Option<HeaderMap> {
    let mut headers = HeaderMap::new();
    for (name, value) in caller {
        let Some(allowed) = CALLER_HEADERS.iter().find(|a| a.eq_ignore_ascii_case(name)) else {
            continue;
        };
        if value.len() > MAX_HEADER_BYTES {
            return None;
        }
        headers.insert(
            HeaderName::from_static(allowed),
            HeaderValue::from_str(value).ok()?,
        );
    }
    for (name, value) in fixed {
        headers.insert(name.clone(), value.clone());
    }
    Some(headers)
}
