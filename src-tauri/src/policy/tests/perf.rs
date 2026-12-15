use super::*;
use std::time::{Duration, Instant};

/// NFR-PERF-07: 50 ms per command, for median and p95 (TC-NFR-024).
const LIMIT: Duration = Duration::from_millis(50);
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

fn percentile(sorted: &[Duration], p: usize) -> Duration {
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
