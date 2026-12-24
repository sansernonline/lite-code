//! The rules of src/core/providers/connections/preset.ts and connection.ts, decided again here: the
//! web view is not trusted to say how a key is sent or where it may go.
use serde::Deserialize;
use std::collections::BTreeMap;
use url::Url;

macro_rules! bundled_files {
    ($($id:literal),*) => {
        &[$(($id, include_str!(concat!("../../../src/config/providers/", $id, ".preset.json")))),*]
    };
}

const BUNDLED: &[(&str, &str)] = bundled_files!(
    "anthropic",
    "deepseek",
    "google",
    "lmstudio",
    "moonshot",
    "ollama",
    "openai",
    "openrouter",
    "xai"
);
/// The longest name DNS allows.
const MAX_HOST_CHARS: usize = 253;
const MAX_URL_BYTES: usize = 2048;
const LOCAL_HOSTS: [&str; 3] = ["localhost", "127.0.0.1", "[::1]"];

#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum Scheme {
    Bearer,
    XApiKey,
    XGoogApiKey,
    None,
}

#[derive(Debug, Deserialize)]
pub struct Auth {
    pub scheme: Scheme,
    #[serde(default)]
    pub headers: BTreeMap<String, String>,
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Preset {
    pub dialect: String,
    pub base_url: String,
    pub auth: Auth,
    pub default_data_route: String,
}

pub fn bundled(id: &str) -> Option<Preset> {
    let (_, text) = BUNDLED.iter().find(|(name, _)| *name == id)?;
    serde_json::from_str(text).ok()
}

/// A bundled preset, else the dialect's usual auth on the cautious third-party route.
pub fn profile(dialect: &str, preset_id: Option<&str>) -> Option<Preset> {
    if let Some(preset) = preset_id.and_then(bundled) {
        return (preset.dialect == dialect).then_some(preset);
    }
    let (scheme, headers) = match dialect {
        "openai_compat" => (Scheme::Bearer, BTreeMap::new()),
        "anthropic" => {
            let version = ("anthropic-version".into(), "2023-06-01".into());
            (Scheme::XApiKey, BTreeMap::from([version]))
        }
        "google" => (Scheme::XGoogApiKey, BTreeMap::new()),
        _ => return None,
    };
    Some(Preset {
        dialect: dialect.into(),
        base_url: String::new(),
        auth: Auth { scheme, headers },
        default_data_route: "third_party".into(),
    })
}

/// `scheme://host:port` when the user has to agree to send messages there: neither this machine nor
/// a bundled provider's own address. The host comes out in its ASCII (punycode) form.
pub fn unknown_destination(base_url: &str) -> Option<String> {
    let url = Url::parse(base_url).ok()?;
    let is_bundled = BUNDLED.iter().any(|(id, _)| {
        bundled(id)
            .and_then(|preset| Url::parse(&preset.base_url).ok())
            .is_some_and(|known| known.origin() == url.origin())
    });
    if is_local(&url) || is_bundled {
        return None;
    }
    Some(format!(
        "{}://{}:{}",
        url.scheme(),
        url.host_str()?,
        url.port_or_known_default()?
    ))
}

pub fn is_local(url: &Url) -> bool {
    url.host_str().is_some_and(|h| LOCAL_HOSTS.contains(&h))
}

/// `on_device` promises the data stays on this machine, so it holds only for a local host.
pub fn data_route_for(base_url: &str, wanted: &str) -> String {
    let is_far = !Url::parse(base_url).is_ok_and(|u| is_local(&u));
    if wanted == "on_device" && is_far {
        return "third_party".into();
    }
    wanted.into()
}

/// https, or plain http to this machine on an on_device route. No `user:pass@`, query or fragment.
pub fn is_allowed_base_url(text: &str, data_route: &str) -> bool {
    let Ok(url) = Url::parse(text) else {
        return false;
    };
    let has_extras = !url.username().is_empty()
        || url.password().is_some()
        || url.query().is_some()
        || url.fragment().is_some();
    let is_long = url.host_str().is_some_and(|h| h.len() > MAX_HOST_CHARS);
    let is_local_http = url.scheme() == "http" && data_route == "on_device" && is_local(&url);
    let is_allowed_scheme = url.scheme() == "https" || is_local_http;
    text.len() <= MAX_URL_BYTES && !has_extras && !is_long && is_allowed_scheme
}
