use super::cpu_time::thread_cpu_time;
use super::*;
use std::time::{Duration, Instant};

/// NFR-PERF-07: 50 ms per command, for median and p95 (TC-NFR-024, TC-NFR-047).
pub const LIMIT: Duration = Duration::from_millis(50);
/// The thread clock ticks in ~15.6 ms steps on Windows, so one send is timed as a batch mean.
const BATCH: u32 = 20;
/// TC-NFR-047: each command kind is sent 100 times.
const SENDS: usize = 100;
const BROKEN: &str = "echo \"unclosed | grep (";
const COMMANDS: usize = 500;

const TEMPLATES: [&str; 25] = [
    "ls -la src/{n}",
    "cat src/module{n}.ts",
    "git status",
    "git diff -- src/module{n}.ts",
    "git log --oneline -n {n}",
    "npm test -- module{n}.spec.ts",
    "npm run build",
    "cargo test policy_{n}",
    "grep -rn \"TODO {n}\" src | head -50",
    "find . -name \"*.{n}.ts\" -not -path \"./node_modules/*\"",
    "rg --glob '*.rs' fn_{n} src-tauri/src",
    "echo done {n} > build/out{n}.txt",
    "mkdir -p build/tmp{n} && cp src/a{n}.ts build/tmp{n}/",
    "mv build/old{n}.js build/new{n}.js",
    "rm -rf build/cache{n}",
    "git commit -m \"wip {n}\"",
    "git push origin feature/{n}",
    "curl -s https://api.example.com/items/{n} | jq '.name'",
    "python scripts/gen{n}.py --out build/gen{n}.json",
    "sed -i 's/foo{n}/bar{n}/g' src/module{n}.ts",
    "tar -czf build/backup{n}.tgz src",
    "docker run --rm -v $(pwd):/w node:22 npm ci",
    "export NODE_ENV=test{n}; node dist/index.js",
    "for f in src/*.ts; do wc -l \"$f\"; done",
    "rm -rf /",
];

fn corpus() -> Vec<String> {
    (0..COMMANDS)
        .map(|i| TEMPLATES[i % TEMPLATES.len()].replace("{n}", &i.to_string()))
        .collect()
}

pub fn percentile(sorted: &[Duration], p: usize) -> Duration {
    sorted[(sorted.len() * p / 100).min(sorted.len() - 1)]
}

#[test]
fn nfr_perf_07_tc_nfr_024_median_and_p95_decision_latency_stay_under_50ms() {
    let config = PolicyConfig::default();
    let mut times: Vec<Duration> = corpus()
        .iter()
        .map(|command| {
            let request = shell(command);
            let start = Instant::now();
            std::hint::black_box(evaluate(&request, &config));
            start.elapsed()
        })
        .collect();
    times.sort();

    let (median, p95, max) = (
        percentile(&times, 50),
        percentile(&times, 95),
        times[times.len() - 1],
    );
    println!("TC-NFR-024 n={COMMANDS} median={median:?} p95={p95:?} max={max:?} limit={LIMIT:?}");

    assert!(
        median <= LIMIT && p95 <= LIMIT,
        "median {median:?}, p95 {p95:?}"
    );
}

/// Gate CPU time of one send, averaged over `BATCH` calls.
pub fn gate_time(request: &Request, config: &PolicyConfig) -> Duration {
    let start = thread_cpu_time();
    for _ in 0..BATCH {
        std::hint::black_box(evaluate(request, config));
    }
    (thread_cpu_time() - start) / BATCH
}

/// Median and p95 of `SENDS` sends of one command.
fn median_and_p95(command: &str) -> (Duration, Duration) {
    let (config, request) = (PolicyConfig::default(), shell(command));
    let mut times: Vec<Duration> = (0..SENDS).map(|_| gate_time(&request, &config)).collect();
    times.sort();
    (percentile(&times, 50), percentile(&times, 95))
}

fn long_command() -> String {
    let words: String = (0..)
        .map(|i| format!(" src/file{i}.ts"))
        .take(1_000)
        .collect();
    format!("ls{words}")[..10_000].to_string()
}

fn twenty_stage_pipe() -> String {
    let filters = (1..20).map(|i| format!("grep -v skip{i}"));
    std::iter::once("cat build.log".to_string())
        .chain(filters)
        .collect::<Vec<_>>()
        .join(" | ")
}

// The bound is for the shipped build; unoptimised, this one takes ~53 ms (release: ~13 ms).
#[test]
#[cfg_attr(
    debug_assertions,
    ignore = "release-only timing: cargo test --release nfr_perf_07_tc_nfr_047"
)]
fn nfr_perf_07_tc_nfr_047_a_10000_character_command_stays_under_50ms() {
    let command = long_command();

    let (median, p95) = median_and_p95(&command);

    println!(
        "TC-NFR-047 long chars={} median={median:?} p95={p95:?}",
        command.len()
    );
    assert_eq!(command.len(), 10_000);
    assert!(
        median <= LIMIT && p95 <= LIMIT,
        "median {median:?}, p95 {p95:?}"
    );
}

#[test]
fn nfr_perf_07_tc_nfr_047_a_20_stage_pipe_stays_under_50ms() {
    let command = twenty_stage_pipe();

    let (median, p95) = median_and_p95(&command);

    println!(
        "TC-NFR-047 pipe stages={} median={median:?} p95={p95:?}",
        command.split(" | ").count()
    );
    assert_eq!(command.split(" | ").count(), 20);
    assert!(
        median <= LIMIT && p95 <= LIMIT,
        "median {median:?}, p95 {p95:?}"
    );
}

#[test]
fn nfr_perf_07_tc_nfr_047_a_broken_command_stays_under_50ms() {
    let (median, p95) = median_and_p95(BROKEN);

    println!("TC-NFR-047 broken median={median:?} p95={p95:?}");
    assert!(
        median <= LIMIT && p95 <= LIMIT,
        "median {median:?}, p95 {p95:?}"
    );
}

#[test]
fn nfr_perf_07_tc_nfr_047_a_broken_command_shows_the_cannot_read_message() {
    let d = decide(BROKEN);

    assert_eq!(
        d.message.as_deref(),
        Some("ระบบอ่านคำสั่งนี้ไม่ออก จึงถือว่าเสี่ยงสูงสุด — ตรวจคำสั่งด้วยตาก่อนอนุญาต หรือปฏิเสธ")
    );
}
