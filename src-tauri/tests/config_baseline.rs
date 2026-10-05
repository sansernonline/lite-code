use serde_json::Value;

fn conf() -> Value {
    serde_json::from_str(include_str!("../tauri.conf.json")).unwrap()
}

fn csp(key: &str) -> String {
    conf()["app"]["security"][key].as_str().unwrap().to_string()
}

#[test]
fn nfr_port_01_prod_csp_is_strict() {
    let csp = csp("csp");
    assert!(csp.contains("default-src 'self'"));
    assert!(!csp.contains("unsafe-eval") && !csp.contains("unsafe-inline"));
}

// Vite dev needs 'unsafe-inline' (React Fast Refresh preamble) but never 'unsafe-eval'.
#[test]
fn nfr_port_01_dev_csp_has_no_eval_and_blocks_framing() {
    let csp = csp("devCsp");
    assert!(!csp.contains("unsafe-eval"));
    assert!(csp.contains("frame-ancestors 'none'"));
}

#[test]
fn nfr_port_01_dev_url_is_loopback() {
    assert!(conf()["build"]["devUrl"]
        .as_str()
        .unwrap()
        .starts_with("http://127.0.0.1"));
}

#[test]
fn nfr_port_01_capabilities_are_core_default_on_main_window_only() {
    let caps: Value = serde_json::from_str(include_str!("../capabilities/default.json")).unwrap();
    let permissions: Vec<&str> = caps["permissions"]
        .as_array()
        .unwrap()
        .iter()
        .map(|p| p.as_str().or_else(|| p["identifier"].as_str()).unwrap())
        .collect();
    assert_eq!(permissions, ["core:default"]);
    assert_eq!(caps["windows"], serde_json::json!(["main"]));
}
