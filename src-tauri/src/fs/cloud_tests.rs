use super::tests::{Fixture, NOW};
use super::*;
use std::path::{Path, PathBuf};

/// A fake key, split so secret scanners do not flag the source file.
const KEY: &str = concat!("sk", "-proj-", "FAKEfake1234FAKEfake5678abcd");
const EMAIL: &str = "somchai.k@example.co.th";
/// The labelled API-key corpus the redactor already passes (TD-05 key rows).
const KEY_VECTORS: &str = include_str!("../../../src/core/secrets/redact-vectors.json");
/// (text, the value that must not survive).
const EMAILS: &[(&str, &str)] = &[
    ("a@b.co", "a@b.co"),
    (
        "mail somchai.k@example.co.th now",
        "somchai.k@example.co.th",
    ),
    ("first+tag@sub.domain.io", "first+tag@sub.domain.io"),
    ("UPPER_CASE@EXAMPLE.COM", "UPPER_CASE@EXAMPLE.COM"),
    ("ติดต่อx-y.z@mail.go.thครับ", "x-y.z@mail.go.th"),
];
const THAI_IDS: &[(&str, &str)] = &[
    ("3101700123456", "3101700123456"),
    ("1-2345-67890-12-1", "1-2345-67890-12-1"),
    ("1 2345 67890 12 1", "1 2345 67890 12 1"),
    ("เลขบัตร3101700123456ครับ", "3101700123456"),
    ("id:1234567890121,", "1234567890121"),
];

fn file(f: &Fixture, folder: &str, text: &str) -> PathBuf {
    let path = f.folder(folder).join("notes.txt");
    std::fs::write(&path, text).unwrap();
    path
}

fn grant_folder(f: &Fixture, path: &Path, local_only: bool) {
    let new = NewGrant {
        path: path.parent().unwrap(),
        level: GrantLevel::ReadOnly,
        expiry: GrantExpiry::UntilRevoked,
        conversation_id: None,
        local_only,
    };
    f.access.grants().create(new, NOW).unwrap();
}

fn send(f: &Fixture, path: &Path, route: DataRoute) -> Result<Masked, FsError> {
    f.access
        .send_to_model(&f.session("conv-1", NOW), path, route)
}

/// Every labelled (text, value) pair: the redactor's key vectors, emails and Thai IDs.
fn corpus() -> Vec<(String, String)> {
    let vectors: Vec<serde_json::Value> = serde_json::from_str(KEY_VECTORS).unwrap();
    let mut cases = Vec::new();
    for v in &vectors {
        let input = v["input"].as_str().unwrap();
        let secrets = v["secrets"].as_array().into_iter().flatten();
        cases.extend(secrets.map(|s| (input.to_string(), s.as_str().unwrap().to_string())));
    }
    let labelled = EMAILS.iter().chain(THAI_IDS);
    cases.extend(labelled.map(|(t, v)| (t.to_string(), v.to_string())));
    cases
}

#[test]
fn fr_fs_04_tc_fs_007_api_keys_and_emails_never_reach_the_cloud_payload() {
    let f = Fixture::new("fs-007");
    let path = file(
        &f,
        "a",
        &format!("OPENAI_API_KEY={KEY}\ncontact: {EMAIL}\n"),
    );
    grant_folder(&f, &path, false);

    let payload = send(&f, &path, DataRoute::Cloud).unwrap().text;

    assert!(
        !payload.contains(KEY) && !payload.contains(EMAIL),
        "{payload}"
    );
}

#[test]
fn fr_fs_04_tc_fs_008_thai_ids_in_every_format_and_the_corpus_at_95_percent_or_more() {
    let cases = corpus();
    let misses: Vec<_> = cases
        .iter()
        .filter(|(t, v)| mask(t).text.contains(v.as_str()))
        .collect();
    let rate = 100.0 * (cases.len() - misses.len()) as f64 / cases.len() as f64;
    println!(
        "masking detection: {rate:.1}% of {} labelled values; missed {misses:?}",
        cases.len()
    );

    let thai_missed = THAI_IDS.iter().any(|(t, v)| mask(t).text.contains(v));

    assert!(rate >= 95.0 && !thai_missed, "{rate:.1}% missed {misses:?}");
}

#[test]
fn fr_fs_12_tc_fs_016_turn_trace_reports_count_and_kind_of_masked_items() {
    let text = format!("key={KEY} to {EMAIL} cc b@c.io id 3101700123456");

    let counts = mask(&text).counts;

    let expected = RedactionCounts {
        api_key: 1,
        email: 2,
        thai_national_id: 1,
    };
    assert_eq!(counts, expected);
}

#[test]
fn fr_fs_04_tc_fs_026_plain_content_reaches_cloud_unchanged_with_zero_masked() {
    let f = Fixture::new("fs-026");
    let path = file(&f, "a", "สวัสดี");
    grant_folder(&f, &path, false);

    let sent = send(&f, &path, DataRoute::Cloud).unwrap();

    assert_eq!(
        (sent.text.as_str(), sent.counts),
        ("สวัสดี", RedactionCounts::default())
    );
}

#[test]
fn fr_fs_12_tc_fs_033_masker_failure_sends_nothing_to_cloud() {
    let broken: fn(&str) -> Masked = |_| panic!("masker down");

    let sent = mask_for_cloud(&format!("key={KEY}"), broken);

    assert_eq!(sent, Err(messages::MASK_FAILED.to_string()));
}

#[test]
fn fr_fs_08_tc_fs_012_local_only_mode_hides_cloud_models_and_locks_network_tools() {
    let mut f = Fixture::new("fs-012");
    f.mode = ModelMode::LocalOnly;
    let path = file(&f, "a", "hello");
    grant_folder(&f, &path, false);

    let routes = selectable_routes(f.mode, &[DataRoute::OnDevice, DataRoute::Cloud]);
    let tool = enable_tool(f.mode, ToolReach::Network);
    let cloud = send(&f, &path, DataRoute::Cloud);

    let locked = tool == Err(messages::NETWORK_TOOL_LOCKED.to_string());
    assert!(routes == [DataRoute::OnDevice] && locked && matches!(cloud, Err(FsError::Denied(_))));
}

#[test]
fn fr_fs_08_tc_fs_029_local_only_mode_still_answers_with_the_on_device_model() {
    let mut f = Fixture::new("fs-029");
    f.mode = ModelMode::LocalOnly;
    let path = file(&f, "a", "hello");
    grant_folder(&f, &path, false);

    let cloud_choices = selectable_routes(f.mode, &[DataRoute::Cloud, DataRoute::Cloud]).len();
    let sent = send(&f, &path, DataRoute::OnDevice).unwrap();

    assert_eq!((cloud_choices, sent.text.as_str()), (0, "hello"));
}

#[test]
fn fr_fs_13_tc_fs_017_local_only_folder_is_blocked_but_normal_folder_sends() {
    let f = Fixture::new("fs-017");
    let restricted = file(&f, "a", "private");
    let normal = file(&f, "b", "public");
    grant_folder(&f, &restricted, true);
    grant_folder(&f, &normal, false);

    let blocked = send(&f, &restricted, DataRoute::Cloud);
    let sent = send(&f, &normal, DataRoute::Cloud);

    let explained = matches!(&blocked, Err(FsError::Denied(r)) if r.contains("เฉพาะโมเดลในเครื่อง"));
    assert!(explained && sent.is_ok(), "{blocked:?}");
}

#[test]
fn fr_fs_13_tc_fs_034_unticked_folder_sends_to_cloud_while_ticked_one_stays_blocked() {
    let f = Fixture::new("fs-034");
    let ticked = file(&f, "a", "private");
    let unticked = file(&f, "b", "public");
    grant_folder(&f, &ticked, true);
    grant_folder(&f, &unticked, false);

    let sent = send(&f, &unticked, DataRoute::Cloud).map(|m| m.text);
    let still_blocked = send(&f, &ticked, DataRoute::Cloud).is_err();

    assert!(sent.as_deref().ok() == Some("public") && still_blocked);
}

#[test]
fn fr_fs_15_tc_fs_036_turning_local_only_off_lets_a_network_tool_be_enabled() {
    let mode = ModelMode::Any;

    let enabled = enable_tool(mode, ToolReach::Network);

    assert_eq!(enabled, Ok(()));
}
