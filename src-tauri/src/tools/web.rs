//! The web tool: a GET over http or https to a public address only. The name is resolved here,
//! every address is checked, and the connection goes to the checked addresses, at each redirect
//! again, so a name cannot point the request into this machine or its network.
use super::local_addr::is_this_machine;
use crate::store::AuditEntry;
use reqwest::{redirect, Url};
use serde_json::Value;
use std::net::{IpAddr, Ipv4Addr, Ipv6Addr, SocketAddr, ToSocketAddrs};
use std::time::Duration;

/// For the whole fetch: every name lookup, redirect and byte.
const DEADLINE: Duration = Duration::from_secs(30);
pub const MAX_PAGE_BYTES: usize = 1024 * 1024;
const MAX_REDIRECTS: usize = 5;

pub(super) const BAD_URL: &str = "เปิดได้เฉพาะที่อยู่ http หรือ https ที่ไม่มีชื่อผู้ใช้หรือรหัสผ่าน";
const INTERNAL: &str = "ไม่เปิดที่อยู่ภายในเครื่องหรือเครือข่ายภายใน — ใช้ได้เฉพาะเว็บสาธารณะ";
const UNREACHABLE: &str = "เปิดหน้าเว็บไม่ได้ — ตรวจที่อยู่และการเชื่อมต่อ แล้วลองใหม่";
pub(super) const TOO_MANY: &str = "หน้าเว็บเปลี่ยนเส้นทางหลายทอดเกินไป จึงหยุด";
pub(super) const TOO_SLOW: &str = "หน้าเว็บตอบช้าเกิน 30 วินาที จึงหยุด — ลองใหม่ภายหลัง";

type Resolve = fn(&str, u16) -> std::io::Result<Vec<SocketAddr>>;

pub struct Web {
    pub(super) deadline: Duration,
    pub(super) resolve: Resolve,
    pub(super) is_own: fn(IpAddr) -> bool,
    /// The one loopback address a test's page is served from; no build of the app can set it.
    #[cfg(test)]
    pub allow: std::sync::Mutex<Option<SocketAddr>>,
}

impl Default for Web {
    fn default() -> Self {
        Self {
            deadline: DEADLINE,
            resolve: |host, port| Ok((host, port).to_socket_addrs()?.collect()),
            is_own: is_this_machine,
            #[cfg(test)]
            allow: Default::default(),
        }
    }
}

pub struct Page {
    pub status: u16,
    pub text: String,
    pub truncated: bool,
}

impl Web {
    /// Dropping the future cancels the fetch.
    pub async fn fetch(&self, url: &str) -> Result<Page, String> {
        let followed = tokio::time::timeout(self.deadline, self.follow(url)).await;
        followed.map_err(|_| TOO_SLOW)?
    }

    async fn follow(&self, url: &str) -> Result<Page, String> {
        let mut url = Url::parse(url).map_err(|_| BAD_URL)?;
        for _ in 0..=MAX_REDIRECTS {
            let response = self.get(&url).await?;
            if !response.status().is_redirection() {
                return read(response).await;
            }
            let next = response.headers().get("location");
            let next = next.and_then(|v| v.to_str().ok()).ok_or(UNREACHABLE)?;
            url = url.join(next).map_err(|_| BAD_URL)?;
        }
        Err(TOO_MANY.into())
    }

    async fn get(&self, url: &Url) -> Result<reqwest::Response, String> {
        check_address(url)?;
        let (Some(host), Some(port)) = (url.host_str(), url.port_or_known_default()) else {
            return Err(BAD_URL.into());
        };
        let bare = host.trim_start_matches('[').trim_end_matches(']');
        // Off the async thread, so the deadline and a stop do not wait for the name server.
        let (resolve, name) = (self.resolve, bare.to_string());
        let looked_up = tauri::async_runtime::spawn_blocking(move || resolve(&name, port));
        let addresses = looked_up
            .await
            .map_err(|_| UNREACHABLE)?
            .map_err(|_| UNREACHABLE)?;
        if addresses.is_empty() {
            return Err(UNREACHABLE.into());
        }
        if !addresses.iter().all(|a| self.may_reach(a)) {
            return Err(INTERNAL.into());
        }
        // No proxy: it would resolve the name again, unchecked.
        let client = reqwest::Client::builder()
            .redirect(redirect::Policy::none())
            .referer(false)
            .no_proxy()
            .resolve_to_addrs(host, &addresses)
            .build()
            .map_err(|_| UNREACHABLE)?;
        client
            .get(url.clone())
            .send()
            .await
            .map_err(|_| UNREACHABLE.into())
    }

    pub(super) fn may_reach(&self, address: &SocketAddr) -> bool {
        #[cfg(test)]
        if *self.allow.lock().unwrap() == Some(*address) {
            return true;
        }
        is_public(address.ip()) && !(self.is_own)(address.ip())
    }
}

/// http or https, and no name or password in the address.
pub(super) fn check_address(url: &Url) -> Result<(), String> {
    let is_web = matches!(url.scheme(), "http" | "https");
    if !is_web || !url.username().is_empty() || url.password().is_some() {
        return Err(BAD_URL.into());
    }
    Ok(())
}

/// Bounded: the rest of a long page is not read.
async fn read(mut response: reqwest::Response) -> Result<Page, String> {
    let status = response.status().as_u16();
    let mut body = Vec::new();
    let mut truncated = false;
    while let Some(chunk) = response.chunk().await.map_err(|_| UNREACHABLE)? {
        let room = MAX_PAGE_BYTES - body.len();
        body.extend_from_slice(&chunk[..chunk.len().min(room)]);
        if chunk.len() > room {
            truncated = true;
            break;
        }
    }
    Ok(Page {
        status,
        text: String::from_utf8_lossy(&body).into_owned(),
        truncated,
    })
}

/// Not loopback, private, link-local (cloud metadata), shared, reserved or multicast.
pub fn is_public(ip: IpAddr) -> bool {
    match ip {
        IpAddr::V4(v4) => is_public_v4(v4),
        IpAddr::V6(v6) => match v6.to_ipv4_mapped() {
            Some(v4) => is_public_v4(v4),
            None => is_public_v6(v6),
        },
    }
}

fn is_public_v4(ip: Ipv4Addr) -> bool {
    let [a, b, c, _] = ip.octets();
    let shared = a == 100 && (64..128).contains(&b);
    let benchmark = a == 198 && (b == 18 || b == 19);
    let protocol = a == 192 && b == 0 && c == 0;
    !(ip.is_loopback()
        || ip.is_private()
        || ip.is_link_local()
        || ip.is_broadcast()
        || ip.is_documentation()
        || a == 0
        || a >= 224
        || shared
        || benchmark
        || protocol)
}

/// Only global unicast, without the ranges that carry an IPv4 address inside (6to4, Teredo).
fn is_public_v6(ip: Ipv6Addr) -> bool {
    let [first, second, ..] = ip.segments();
    let is_global = first & 0xe000 == 0x2000;
    let is_tunnel = first == 0x2002 || (first == 0x2001 && second < 0x0200);
    let is_documentation = first == 0x2001 && second == 0x0db8;
    is_global && !is_tunnel && !is_documentation
}

/// The page asked for, without its query; the log masks secrets as it writes.
pub fn audit_entry(url: &str) -> AuditEntry {
    AuditEntry {
        category: "other",
        actor_type: "agent",
        actor_ref: Some("builtin".into()),
        action: "web_fetch".into(),
        target: Some(url.split(['?', '#']).next().unwrap_or_default().into()),
        result: "ok",
        command_request_id: None,
        device_id: None,
        user_id: None,
        details: Value::Null,
    }
}
