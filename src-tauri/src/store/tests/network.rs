use super::*;
use std::path::Path;
use std::process::Command;
use std::sync::atomic::{AtomicBool, Ordering};

/// Every TCP/UDP socket this process owns, as the OS reports it.
fn sockets_of_this_process() -> Vec<String> {
    let pid = std::process::id().to_string();
    let lines = |out: std::process::Output| -> Vec<String> {
        assert!(out.status.success(), "socket listing command failed");
        String::from_utf8_lossy(&out.stdout)
            .lines()
            .map(str::to_string)
            .collect()
    };
    if cfg!(windows) {
        let out = Command::new("netstat").arg("-ano").output().unwrap();
        lines(out)
            .into_iter()
            .filter(|l| l.split_whitespace().last() == Some(pid.as_str()))
            .collect()
    } else if cfg!(target_os = "macos") {
        // lsof exits 1 when the process has no socket at all; anything else means it did not run.
        let out = Command::new("lsof")
            .args(["-nP", "-a", "-p", &pid, "-i"])
            .output()
            .unwrap();
        let no_sockets = out.status.code() == Some(1) && out.stderr.is_empty();
        assert!(out.status.success() || no_sockets, "lsof failed");
        String::from_utf8_lossy(&out.stdout)
            .lines()
            .skip(1)
            .map(str::to_string)
            .collect()
    } else {
        let out = Command::new("ss").arg("-tunap").output().unwrap();
        lines(out)
            .into_iter()
            .filter(|l| l.contains(&format!("pid={pid},")))
            .collect()
    }
}

fn use_the_whole_store(dir: &TempDir) {
    let secrets = MemoryStore::default();
    let store = Store::open(&dir.db(), &secrets).unwrap();
    let conv = seed_turns(&store, 3);
    let mut autosave = Autosave::default();
    autosave.edit(std::time::Instant::now(), &conv, "draft");
    store.rotate_key(&secrets).unwrap();
    store.working_context(&conv).unwrap();
    // Keep the store open while the sockets are listed.
    assert!(
        sockets_of_this_process().is_empty(),
        "{:?}",
        sockets_of_this_process()
    );
}

/// Lists this process's sockets again and again on another thread while `work` runs.
fn sockets_seen_during(work: impl FnOnce()) -> (usize, Vec<String>) {
    let done = AtomicBool::new(false);
    std::thread::scope(|scope| {
        let sampler = scope.spawn(|| {
            let (mut samples, mut seen) = (0, Vec::new());
            while samples < 2 || !done.load(Ordering::SeqCst) {
                seen.extend(sockets_of_this_process());
                samples += 1;
            }
            (samples, seen)
        });
        work();
        done.store(true, Ordering::SeqCst);
        sampler.join().unwrap()
    })
}

// In a process of its own: other tests keep loopback sockets open in this one.
#[test]
fn fr_data_05_tc_data_006_core_store_init_and_use_open_no_port_and_no_connection() {
    let child = Command::new(std::env::current_exe().unwrap())
        .args(["socket_listing_child", "--ignored", "--nocapture"])
        .output()
        .unwrap();

    let report = String::from_utf8_lossy(&child.stdout).into_owned()
        + &String::from_utf8_lossy(&child.stderr);
    assert!(child.status.success(), "{report}");
    assert!(
        report.contains("1 passed"),
        "the child did not run: {report}"
    );
}

#[test]
#[ignore = "child half of the no-port test"]
fn socket_listing_child_uses_the_whole_store() {
    let dir = TempDir::new("noport");

    let (samples, seen) = sockets_seen_during(|| use_the_whole_store(&dir));

    assert!(samples >= 2, "sampled only {samples} time(s)");
    assert!(seen.is_empty(), "{seen:?}");
}

// Proves the check above can see a socket, so its empty result means something.
#[test]
fn fr_data_05_tc_data_006_socket_probe_detects_a_listener() {
    let listener = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
    let port = format!(":{}", listener.local_addr().unwrap().port());

    assert!(sockets_of_this_process().iter().any(|l| l.contains(&port)));
}

fn rust_sources(dir: &Path, out: &mut Vec<std::path::PathBuf>) {
    for entry in std::fs::read_dir(dir).unwrap() {
        let path = entry.unwrap().path();
        let name = path.file_name().unwrap().to_string_lossy().to_string();
        if name == "tests" || name == "tests.rs" {
            continue;
        }
        if path.is_dir() {
            rust_sources(&path, out);
        } else if name.ends_with(".rs") {
            out.push(path);
        }
    }
}

// CON-07: the app never listens. Only `providers/` and the web tool (FR-TOOL-01), which checks every
// address it resolves, may call out.
const OUTBOUND_CLIENT: &str = "reqwest";
const OUTBOUND_DIR: &str = "providers";
const WEB_TOOL: &str = "tools/web.rs";
const WEB_TOOL_APIS: [&str; 2] = [OUTBOUND_CLIENT, "ToSocketAddrs"];

const NETWORK_APIS: &[&str] = &[
    "TcpListener",
    "TcpStream",
    "UdpSocket",
    "UnixListener",
    "TcpSocket",
    "tokio::net",
    "socket2",
    "mio::",
    "ToSocketAddrs",
    "reqwest",
    "hyper",
    "ureq",
    "tauri_plugin_localhost",
    "tauri_plugin_http",
];

#[test]
fn fr_data_05_tc_data_006_shipped_rust_code_has_no_listener_or_network_client() {
    let src = Path::new(env!("CARGO_MANIFEST_DIR")).join("src");
    let mut files = Vec::new();
    rust_sources(&src, &mut files);

    let hits: Vec<String> = files
        .iter()
        .flat_map(|f| {
            let text = std::fs::read_to_string(f).unwrap();
            let is_client = f.starts_with(src.join(OUTBOUND_DIR));
            let is_web_tool = *f == src.join(WEB_TOOL);
            NETWORK_APIS
                .iter()
                .filter(move |api| !(is_client && **api == OUTBOUND_CLIENT))
                .filter(move |api| !(is_web_tool && WEB_TOOL_APIS.contains(api)))
                .filter(move |api| text.contains(*api))
                .map(move |api| format!("{}: {api}", f.display()))
        })
        .collect();

    assert!(files.len() > 5, "scan found too few files");
    assert!(hits.is_empty(), "{hits:?}");
}

const NETWORK_CRATES: &[&str] = &[
    "reqwest",
    "hyper",
    "ureq",
    "isahc",
    "surf",
    "curl",
    "axum",
    "actix-web",
    "warp",
    "tokio-tungstenite",
    "tauri-plugin-http",
    "tauri-plugin-localhost",
    "tauri-plugin-updater",
    "sentry",
    "opentelemetry",
];

#[test]
fn fr_obs_05_tc_obs_005_no_network_client_or_telemetry_crate_is_a_direct_dependency() {
    let manifest = include_str!("../../../Cargo.toml");
    let deps: Vec<&str> = manifest
        .lines()
        .filter_map(|l| l.split_once('=').map(|(name, _)| name.trim()))
        .collect();

    let found: Vec<&&str> = NETWORK_CRATES
        .iter()
        .filter(|c| **c != OUTBOUND_CLIENT && deps.contains(c))
        .collect();

    assert!(deps.contains(&"rusqlite"), "manifest parse found no deps");
    assert!(found.is_empty(), "{found:?}");
}

#[test]
fn fr_data_05_tc_data_006_tauri_config_enables_no_plugin_and_no_remote_url() {
    let conf = include_str!("../../../tauri.conf.json");

    assert!(!conf.contains("\"plugins\""));
    assert!(!conf.contains("\"remote\""));
}

// Crates the store itself depends on; their whole tree must stay free of network code.
const STORE_CRATES: &[&str] = &["rusqlite", "uuid", "getrandom", "zeroize"];
const TRANSITIVE_NETWORK_CRATES: &[&str] = &[
    "tokio",
    "mio",
    "socket2",
    "hyper",
    "h2",
    "reqwest",
    "ureq",
    "curl",
    "isahc",
    "tungstenite",
];

/// Every crate reachable from `roots` in Cargo.lock (all versions merged).
fn lock_tree(lock: &str, roots: &[&str]) -> std::collections::BTreeSet<String> {
    let mut deps: HashMap<&str, Vec<&str>> = HashMap::new();
    for package in lock.split("[[package]]").skip(1) {
        let name = package
            .lines()
            .find_map(|l| l.strip_prefix("name = \""))
            .map(|n| n.trim_end_matches('"'))
            .unwrap();
        let list = package
            .split("dependencies = [")
            .nth(1)
            .and_then(|d| d.split(']').next())
            .unwrap_or("");
        let names = list
            .split('"')
            .skip(1)
            .step_by(2)
            .map(|d| d.split(' ').next().unwrap());
        deps.entry(name).or_default().extend(names);
    }
    let mut seen = std::collections::BTreeSet::new();
    let mut queue: Vec<&str> = roots.to_vec();
    while let Some(name) = queue.pop() {
        if seen.insert(name.to_string()) {
            queue.extend(deps.get(name).into_iter().flatten());
        }
    }
    seen
}

#[test]
fn fr_obs_05_tc_obs_005_store_dependency_tree_has_no_network_crate() {
    let tree = lock_tree(include_str!("../../../Cargo.lock"), STORE_CRATES);

    let found: Vec<&&str> = TRANSITIVE_NETWORK_CRATES
        .iter()
        .filter(|c| tree.contains(**c))
        .collect();

    assert!(
        tree.contains("libsqlite3-sys"),
        "Cargo.lock parse found no tree"
    );
    assert!(found.is_empty(), "{found:?}");
}
