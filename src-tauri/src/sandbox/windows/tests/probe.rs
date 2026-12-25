//! Test probe: the test binary runs itself as the confined child, filtered to `probe_child`, which
//! performs the steps with real file and socket calls and prints what the OS refused.
use super::*;
use std::time::Duration;

const CHILD_TEST: &str = "sandbox::windows::tests::probe::probe_child";
/// Marks the argument that carries the steps; libtest takes it as one more name filter.
const STEPS_ARG: &str = "lite-code-probe:";
const MARK: &str = "lite-code-probe\t";
const DEADLINE: Duration = Duration::from_secs(60);
const CONNECT_WAIT: Duration = Duration::from_secs(3);

pub fn run(steps: &[Step], profile: &Profile, confinement: Confinement) -> io::Result<Run> {
    let raw: Vec<Vec<String>> = steps.iter().map(encode).collect();
    let run = run_raw(&raw, profile, confinement)?;
    Ok(read_marks(run, steps, profile))
}

/// The child's steps as words (`["udp", "1.1.1.1:53"]`); its `out` lines come back in stdout.
pub fn run_raw(
    steps: &[Vec<String>],
    profile: &Profile,
    confinement: Confinement,
) -> io::Result<Run> {
    let rules = profile.write_roots.rules();
    let cwd = match rules.writable_roots.first() {
        Some(root) => root.clone(),
        None => std::env::current_dir()?,
    };
    let encoded = serde_json::to_string(steps)?;
    let program = std::env::current_exe()?;
    let mut child = Command::new(&program);
    child
        .args([
            CHILD_TEST,
            "--exact",
            "--nocapture",
            "--test-threads=1",
            "-q",
        ])
        .arg(format!("{STEPS_ARG}{encoded}"))
        .current_dir(cwd);
    let argv = std::iter::once(child.get_program())
        .chain(child.get_args())
        .map(|a| a.to_string_lossy().into_owned())
        .collect();
    start(
        (child, argv),
        profile,
        confinement,
        (DEADLINE, &Stop::new()),
    )
}

/// The child's `out` lines from a `run_raw` run.
pub fn outs(run: &Run) -> Vec<String> {
    let prefix = format!("{MARK}out\t");
    let lines = run
        .stdout
        .lines()
        .filter_map(|l| l.strip_prefix(prefix.as_str()));
    lines.map(str::to_string).collect()
}

fn encode(step: &Step) -> Vec<String> {
    let text = |p: &Path| p.display().to_string();
    match step {
        Step::Write { path, text: t } => vec!["write".into(), text(path), t.clone()],
        // The child may not even read the target, so the parent says whether it is a folder.
        Step::Link { link, target } => {
            let kind = if target.is_dir() { "dir" } else { "file" };
            vec!["link".into(), text(link), text(target), kind.into()]
        }
        Step::List(dir) => vec!["list".into(), text(dir)],
        Step::SetEnv { name, value } => vec!["setenv".into(), name.clone(), value.clone()],
        Step::PrintEnv(name) => vec!["printenv".into(), name.clone()],
        Step::Connect { host, .. } => vec!["connect".into(), host.clone()],
    }
}

/// The child's report back into a `Run`; libtest's own lines are dropped.
fn read_marks(run: Run, steps: &[Step], profile: &Profile) -> Run {
    let lines: Vec<String> = run
        .stdout
        .lines()
        .filter_map(|l| l.strip_prefix(MARK).map(str::to_string))
        .collect();
    let mut out = Run {
        stdout: String::new(),
        ..run
    };
    for line in lines {
        match line.split_once('\t') {
            Some(("out", value)) => out.stdout += &format!("{value}\n"),
            Some(("refused", i)) => out.blocked.extend(blocked(steps, i, profile)),
            Some(("resolve-refused", i)) => {
                let block = blocked(steps, i, profile);
                if let Some(b) = &block {
                    out.stdout += &format!("resolve refused: {}\n", b.target);
                }
                out.blocked.extend(block);
            }
            _ => {}
        }
    }
    out
}

fn blocked(steps: &[Step], index: &str, profile: &Profile) -> Option<Blocked> {
    let step = steps.get(index.parse::<usize>().ok()?)?;
    let (kind, target) = match step {
        Step::Write { path, .. } | Step::Link { link: path, .. } => {
            let kind = profile.write_roots.check(path).err();
            let kind = kind.map_or(BlockKind::ProtectedPath, |b| b.kind);
            (kind, path.display().to_string())
        }
        Step::Connect { host, .. } => (BlockKind::NetworkNotAllowed, host.clone()),
        _ => return None,
    };
    Some(Blocked { kind, target })
}

/// Runs in the confined child only: without the steps argument it is an empty test.
#[test]
fn probe_child() {
    let Some(arg) = std::env::args().find_map(|a| a.strip_prefix(STEPS_ARG).map(str::to_string))
    else {
        return;
    };
    let steps: Vec<Vec<String>> = serde_json::from_str(&arg).unwrap();
    for (i, step) in steps.iter().enumerate() {
        let parts: Vec<&str> = step.iter().map(String::as_str).collect();
        let refused = match parts.as_slice() {
            ["write", path, text] => std::fs::write(path, text).is_err(),
            ["link", link, target, kind] => make_link(link, target, *kind == "dir").is_err(),
            ["list", dir] => list(dir),
            ["setenv", name, value] => {
                std::env::set_var(name, value);
                false
            }
            ["printenv", name] => say("out", &std::env::var(name).unwrap_or_default()),
            ["tcp", addr] => say(
                "out",
                &format!("tcp {addr} {}", reach(connects(&parse(addr)))),
            ),
            ["udp", addr] => say("out", &format!("udp {addr} {}", reach(dns_answer(addr)))),
            ["resolve", host] => say(
                "out",
                &format!("resolve {host} {}", reach(resolve(host).is_some())),
            ),
            ["tcpname", host] => {
                let reached = resolve(host).is_some_and(|addrs| connects(&addrs));
                say("out", &format!("tcpname {host} {}", reach(reached)))
            }
            ["findwindow", title] => {
                say("out", &format!("findwindow {}", reach(window_found(title))))
            }
            ["connect", host] => match resolve(host) {
                Some(addrs) => !connects(&addrs),
                None => say("resolve-refused", &i.to_string()),
            },
            _ => panic!("unknown probe step {parts:?}"),
        };
        if refused {
            say("refused", &i.to_string());
        }
    }
}

fn say(kind: &str, value: &str) -> bool {
    println!("{MARK}{kind}\t{value}");
    false
}

fn list(dir: &str) -> bool {
    let entries = std::fs::read_dir(dir).into_iter().flatten().flatten();
    for entry in entries {
        say("out", &entry.file_name().to_string_lossy());
    }
    false
}

/// A window titled `title` on this process's desktop, and a message posted to it.
fn window_found(title: &str) -> bool {
    use windows_sys::Win32::UI::WindowsAndMessaging::{FindWindowW, PostMessageW, WM_NULL};
    // SAFETY: the title is null-terminated; a missing window returns null.
    let window = unsafe { FindWindowW(std::ptr::null(), ffi::wide(title).as_ptr()) };
    // SAFETY: posting WM_NULL does nothing to a window that gets it.
    !window.is_null() && unsafe { PostMessageW(window, WM_NULL, 0, 0) } != 0
}

fn reach(ok: bool) -> &'static str {
    if ok {
        "reached"
    } else {
        "refused"
    }
}

fn parse(addr: &str) -> Vec<std::net::SocketAddr> {
    addr.parse().into_iter().collect()
}

/// A DNS query for `example.com` straight to `addr`, not through Windows' DNS client: true when
/// any answer comes back.
fn dns_answer(addr: &str) -> bool {
    let query: [u8; 29] = [
        0x12, 0x34, 1, 0, 0, 1, 0, 0, 0, 0, 0, 0, 7, b'e', b'x', b'a', b'm', b'p', b'l', b'e', 3,
        b'c', b'o', b'm', 0, 0, 1, 0, 1,
    ];
    let Ok(socket) = std::net::UdpSocket::bind("0.0.0.0:0") else {
        return false;
    };
    let mut answer = [0u8; 512];
    socket.set_read_timeout(Some(CONNECT_WAIT)).is_ok()
        && socket.send_to(&query, addr).is_ok()
        && socket.recv(&mut answer).is_ok_and(|n| n > 0)
}

/// The name lookup alone, so a refused lookup is told apart from a refused connect.
fn resolve(host: &str) -> Option<Vec<std::net::SocketAddr>> {
    use std::net::ToSocketAddrs;
    let addrs: Vec<_> = (host, 443).to_socket_addrs().ok()?.collect();
    (!addrs.is_empty()).then_some(addrs)
}

fn connects(addrs: &[std::net::SocketAddr]) -> bool {
    addrs
        .iter()
        .any(|a| std::net::TcpStream::connect_timeout(a, CONNECT_WAIT).is_ok())
}

/// A junction for folders, as the fake makes it: no admin or Developer Mode needed.
fn make_link(link: &str, target: &str, is_dir: bool) -> io::Result<()> {
    if !is_dir {
        return std::os::windows::fs::symlink_file(target, link);
    }
    let made = Command::new("cmd")
        .args(["/C", "mklink", "/J"])
        .arg(link)
        .arg(target)
        .output()?;
    if made.status.success() {
        Ok(())
    } else {
        Err(io::Error::other(
            String::from_utf8_lossy(&made.stderr).into_owned(),
        ))
    }
}
