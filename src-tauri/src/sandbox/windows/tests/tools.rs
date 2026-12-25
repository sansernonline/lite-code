//! D129: what the sandbox user must be able to run, what it must not reach on the network, and how
//! long a command takes. All need `lite-code sandbox setup`.
use super::probe::{outs, run_raw};
use super::*;
use std::io::Write;

fn ok_in_sandbox(line: &str) -> Run {
    let world = World::new("r5-tool");
    std::fs::write(world.path("hi.cmd"), "@echo hi-from-batch\r\n").unwrap();
    std::fs::write(world.path("a.txt"), "a").unwrap();
    run(&world.ws.0, line)
}

#[test]
fn d129_cmd_builtins_and_batch_files_run_in_the_sandbox() {
    need_setup!("d129_cmd");

    let runs = ["dir", ".\\hi.cmd", "type a.txt"].map(|line| ok_in_sandbox(line).exit_code);
    let bare = ok_in_sandbox("hi.cmd");

    assert_eq!(runs, [Some(0); 3]);
    // D157: the working folder is not searched for a bare name.
    assert!(
        bare.exit_code != Some(0) && !bare.stdout.contains("hi-from-batch"),
        "{bare:?}"
    );
}

#[test]
fn d129_node_npm_and_git_run_in_the_sandbox() {
    need_setup!("d129_node_npm_git");

    let runs = ["node --version", "npm --version", "git --version"].map(ok_in_sandbox);

    let failed: Vec<_> = runs.iter().filter(|r| r.exit_code != Some(0)).collect();
    assert!(failed.is_empty(), "{failed:?}");
}

/// A folder in TEMP about the size of this repository without its build output (about 20,000
/// files), not the repository itself: a test must not grant the owner's real project. It goes,
/// grant and all, when the test ends.
fn project_sized_folder() -> crate::store::tests::TempDir {
    let folder = crate::store::tests::TempDir::new("r6a-size");
    for package in 0..2_000 {
        let dir = folder.0.join(format!("node_modules/pkg{package}/lib"));
        std::fs::create_dir_all(&dir).unwrap();
        for file in 0..10 {
            std::fs::write(dir.join(format!("f{file}.js")), "x").unwrap();
        }
    }
    folder
}

/// The fastest of five runs, which is what the code itself costs: writing 20,000 files and their
/// permissions keeps the disk busy for a while after (D135: 1.0–1.7 s once settled, 5.3 s before).
#[test]
fn d129_a_command_on_a_project_sized_folder_takes_at_most_five_seconds() {
    need_setup!("d129_five_seconds");
    let folder = project_sized_folder();
    let root = folder.0.canonicalize().unwrap();
    run(&root, "exit 0");

    let took = [0; 5].map(|_| {
        let started = std::time::Instant::now();
        assert_eq!(run(&root, "exit 0").exit_code, Some(0));
        started.elapsed()
    });

    let fastest = took.iter().min().unwrap();
    assert!(*fastest <= Duration::from_secs(5), "{took:?}");
}

/// D132: the `NUL` device and pipes take writes. `&&`, so a refused write to `NUL` fails the test.
#[test]
fn r6a_writing_to_nul_and_through_a_pipe_still_works() {
    need_setup!("r6a_nul");

    let run = ok_in_sandbox("echo x> nul && echo piped| findstr piped");

    assert_eq!((run.exit_code, run.stdout.trim()), (Some(0), "piped"));
}

/// Every way out the filters must stop: TCP and UDP (a DNS query straight to a server) over IPv4
/// and IPv6, a connection by name, and a connection back to this machine. A name lookup alone is
/// not here: Windows' DNS client service makes it, not the sandbox user (`wfp`).
fn network_steps(loopback: &str) -> Vec<Vec<String>> {
    let step = |kind: &str, to: &str| vec![kind.to_string(), to.to_string()];
    vec![
        step("tcp", "1.1.1.1:443"),
        step("udp", "1.1.1.1:53"),
        step("tcp", "[2606:4700:4700::1111]:443"),
        step("udp", "[2606:4700:4700::1111]:53"),
        step("tcpname", "one.one.one.one"),
        step("tcp", loopback),
    ]
}

#[test]
fn d129_the_sandbox_user_reaches_no_network_not_even_this_machine() {
    need_setup!("d129_network");
    let world = World::new("r5-net");
    let listener = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
    let loopback = listener.local_addr().unwrap().to_string();

    let run = run_raw(
        &network_steps(&loopback),
        &world.profile(),
        Confinement::Enforced,
    )
    .unwrap();

    let lines = outs(&run);
    let reached: Vec<&String> = lines.iter().filter(|l| l.ends_with("reached")).collect();
    assert_eq!(
        (reached.len(), lines.len()),
        (0, 6),
        "{lines:?} {}",
        run.stderr
    );
}

/// The control: with the sandbox off the same steps get out, or the test above would also pass on
/// a machine with no network.
#[test]
fn d129_the_same_network_steps_get_out_when_the_sandbox_is_off() {
    let _one_at_a_time = os_backend_lock();
    let online = "1.1.1.1:443".parse().unwrap();
    if std::net::TcpStream::connect_timeout(&online, Duration::from_secs(3)).is_err() {
        eprintln!("skip: no internet on this machine, so the control cannot run");
        return;
    }
    let world = World::new("r5-net-control");
    let listener = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
    let loopback = listener.local_addr().unwrap().to_string();
    let ipv4 = network_steps(&loopback)
        .into_iter()
        .filter(|s| !s[1].starts_with('['))
        .collect::<Vec<_>>();

    let run = run_raw(&ipv4, &world.profile(), Confinement::WaivedOnce).unwrap();

    let lines = outs(&run);
    let reached = lines.iter().filter(|l| l.ends_with("reached")).count();
    assert_eq!(reached, ipv4.len(), "{lines:?}");
}

/// Review round 4 item 2: what the user filters cannot see, recorded as it is on this machine and
/// never asserted as blocked. Windows' DNS client service looks names up for the sandbox user, and
/// its SMB and WebDAV clients open `\\host` paths themselves; the runner refuses such a path
/// written out, so this one is put together inside cmd.
#[test]
fn r6a_what_goes_out_through_system_services_is_recorded() {
    need_setup!("r6a_system_services");
    let world = World::new("r6a-services");
    let lookup = vec![vec!["resolve".to_string(), "one.one.one.one".to_string()]];

    let named = run_raw(&lookup, &world.profile(), Confinement::Enforced).unwrap();
    let smb = run(&world.ws.0, "set s=\\& call dir %s%%s%127.0.0.1\\c$");

    let record = format!(
        "RECORD dns-through-dnscache: {:?} · smb-through-redirector: exit {:?} {}",
        outs(&named),
        smb.exit_code,
        smb.stderr.trim()
    );
    let _ = writeln!(std::io::stderr(), "{record}");
    assert_eq!(outs(&named).len(), 1);
}
