//! What one sandboxed run may touch: write roots, network allowlist, secrets and environment.
use super::backend::{BlockKind, Blocked};
use super::network::NetAllowlist;
use super::paths::WriteRoots;
use crate::keychain::Secret;
use std::collections::BTreeMap;
use std::fmt;

const HTTPS_PORT: u16 = 443;

/// A key the process may use without ever seeing it (FR-SBX-07). The real value goes only into
/// `header`, only over https, only to `destinations` on `port`.
pub struct SecretBinding {
    pub env_name: String,
    pub value: Secret,
    pub destinations: NetAllowlist,
    pub header: String,
    pub port: u16,
}

impl SecretBinding {
    pub fn new(env_name: &str, value: Secret, destinations: NetAllowlist, header: &str) -> Self {
        Self {
            env_name: env_name.into(),
            value,
            destinations,
            header: header.into(),
            port: HTTPS_PORT,
        }
    }

    pub fn placeholder(&self) -> String {
        format!("LITE_CODE_PLACEHOLDER_{}", self.env_name)
    }

    fn may_fill(&self, request: &Outbound) -> bool {
        request.scheme == "https"
            && request.port == self.port
            && self.destinations.allows(&request.host)
    }
}

/// One request leaving the sandbox through the network proxy. The proxies of rows 6a–6c hand the
/// reply back as is and never follow a redirect, so a filled-in key cannot be carried to a host
/// the binding does not name.
#[derive(Clone, PartialEq, Eq)]
pub struct Outbound {
    pub scheme: String,
    pub host: String,
    pub port: u16,
    /// Path and query.
    pub target: String,
    pub headers: Vec<(String, String)>,
    pub body: String,
}

impl Outbound {
    pub fn https(host: &str, headers: Vec<(String, String)>) -> Self {
        Self {
            scheme: "https".into(),
            host: host.into(),
            port: HTTPS_PORT,
            target: "/".into(),
            headers,
            body: String::new(),
        }
    }
}

/// Header values and the body can hold a filled-in key, so they never reach a log.
impl fmt::Debug for Outbound {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let names: Vec<&str> = self.headers.iter().map(|(k, _)| k.as_str()).collect();
        f.debug_struct("Outbound")
            .field("scheme", &self.scheme)
            .field("host", &self.host)
            .field("port", &self.port)
            .field("target", &self.target)
            .field("header_names", &names)
            .field("body_len", &self.body.len())
            .finish()
    }
}

#[derive(Default)]
pub struct Profile {
    pub write_roots: WriteRoots,
    pub network: NetAllowlist,
    pub secrets: Vec<SecretBinding>,
    pub env: BTreeMap<String, String>,
}

const NO_CWD_SEARCH: &str = "NoDefaultCurrentDirectoryInExePath";

impl Profile {
    /// The environment inside: each secret's variable holds its placeholder, never the value.
    pub fn sandbox_env(&self) -> BTreeMap<String, String> {
        let mut env = self.env.clone();
        for s in &self.secrets {
            env.insert(s.env_name.clone(), s.placeholder());
        }
        // `cmd` looks for a program in the current folder before `PATH`, so a file there would
        // stand in for it. Set last: no variable of the call switches it back.
        env.retain(|name, _| !name.eq_ignore_ascii_case(NO_CWD_SEARCH));
        env.insert(NO_CWD_SEARCH.into(), "1".into());
        env
    }

    /// The proxy: hosts off the list are refused (FR-SBX-04). A placeholder becomes the real value
    /// only in its own header of a request its binding allows (FR-SBX-07); a placeholder anywhere
    /// else (another header, the URL, the body) is an attempt to move the key, so the request is
    /// refused.
    pub fn forward(&self, request: &Outbound) -> Result<Outbound, Blocked> {
        let refused = || Blocked {
            kind: BlockKind::NetworkNotAllowed,
            target: request.host.clone(),
        };
        if !self.network.allows(&request.host) {
            return Err(refused());
        }
        let mut sent = request.clone();
        for s in &self.secrets {
            let placeholder = s.placeholder();
            if placeholder_outside_header(request, s, &placeholder) {
                return Err(refused());
            }
            if !s.may_fill(request) {
                continue;
            }
            for (_, value) in sent.headers.iter_mut().filter(|(k, _)| is(k, &s.header)) {
                *value = value.replace(&placeholder, s.value.expose());
            }
        }
        Ok(sent)
    }

    /// Replies pass back through the proxy too, so a destination that echoes the key cannot hand
    /// it to the process. Known limit: only the exact value is masked, not an encoded echo of it
    /// (base64, URL encoding).
    pub fn mask(&self, reply: &str) -> String {
        let masked = reply.to_string();
        self.secrets.iter().fold(masked, |text, s| {
            text.replace(s.value.expose(), &s.placeholder())
        })
    }
}

fn is(name: &str, header: &str) -> bool {
    name.eq_ignore_ascii_case(header)
}

fn placeholder_outside_header(request: &Outbound, s: &SecretBinding, placeholder: &str) -> bool {
    let in_other_header = request
        .headers
        .iter()
        .any(|(k, v)| !is(k, &s.header) && v.contains(placeholder));
    in_other_header || request.target.contains(placeholder) || request.body.contains(placeholder)
}
