use super::*;
use crate::keychain::Secret;

const KEY: &str = "sk-real-1234";
const API: &str = "api.openai.example";

fn connect(host: &str) -> Step {
    Step::Connect {
        host: host.into(),
        header: "authorization".into(),
        from_env: "OPENAI_API_KEY".into(),
    }
}

/// The key may go to `API` only; `mirror.example` is reachable but must not get it.
fn profile_with_key(world: &World) -> Profile {
    let mut destinations = NetAllowlist::default();
    destinations.add(API).unwrap();
    let mut profile = world.profile();
    profile.network.add(API).unwrap();
    profile.network.add("mirror.example").unwrap();
    profile.secrets.push(SecretBinding::new(
        "OPENAI_API_KEY",
        Secret::new(KEY.into()),
        destinations,
        "authorization",
    ));
    profile
}

#[test]
fn fr_sbx_04_tc_sbx_004_network_is_refused_by_default_and_passes_once_the_domain_is_allowed() {
    let world = World::new("tc004");
    let fake = FakeBackend::default();
    let call = || probe(vec![connect("api.example.com")]);
    let curl = job("curl https://api.example.com");
    let mut profile = world.profile();
    profile.network.add("api.example.com").unwrap();

    let closed = world.launcher(&fake).run(&curl, &call()).unwrap();
    let open = world
        .launcher_with(&fake, profile)
        .run(&curl, &call())
        .unwrap();

    assert_eq!(
        closed.blocked,
        [Blocked {
            kind: BlockKind::NetworkNotAllowed,
            target: "api.example.com".into()
        }]
    );
    assert!(open.blocked.is_empty());
    assert_eq!(fake.wire.lock().unwrap().len(), 1);
}

/// Partial: the approval window is a later row, and a request carries no domains of its own yet,
/// so this checks the list the window will show.
#[test]
fn fr_sbx_04_tc_sbx_005_the_approval_window_gets_the_allowed_domains_before_the_user_decides() {
    let world = World::new("tc005");
    let mut profile = world.profile();
    profile.network.add("registry.npmjs.org").unwrap();
    profile.network.add("API.Example.com.").unwrap();

    let shown = serde_json::to_value(&profile.network).unwrap();

    assert_eq!(
        shown,
        serde_json::json!(["api.example.com", "registry.npmjs.org"])
    );
}

#[test]
fn fr_sbx_07_tc_sbx_008_the_process_sees_only_a_placeholder_and_only_the_destination_gets_the_key()
{
    let world = World::new("tc008");
    let fake = FakeBackend::default();
    let profile = profile_with_key(&world);
    let placeholder = profile.secrets[0].placeholder();
    let steps = vec![
        Step::PrintEnv("OPENAI_API_KEY".into()),
        connect(API),
        connect("mirror.example"),
    ];

    let run = world
        .launcher_with(&fake, profile)
        .run(&job("printenv OPENAI_API_KEY"), &probe(steps))
        .unwrap();

    assert!(run.stdout.starts_with(&format!("{placeholder}\n")));
    assert!(!run.stdout.contains(KEY));
    let sent: Vec<String> = fake
        .wire
        .lock()
        .unwrap()
        .iter()
        .map(|o| o.headers[0].1.clone())
        .collect();
    assert_eq!(sent, [KEY.to_string(), placeholder]);
}

#[test]
fn fr_sbx_07_tc_sbx_017_a_call_to_the_allowed_destination_carries_the_key_and_succeeds() {
    let world = World::new("tc017");
    let fake = FakeBackend::default();
    let profile = profile_with_key(&world);
    let placeholder = profile.secrets[0].placeholder();

    let run = world
        .launcher_with(&fake, profile)
        .run(
            &job("curl https://api.openai.example/v1/models"),
            &probe(vec![connect(API)]),
        )
        .unwrap();

    assert_eq!(fake.wire.lock().unwrap()[0].headers[0].1, KEY);
    assert_eq!(run.stdout, format!("200 authorization: {placeholder}\n"));
}

fn to_api(world: &World, change: impl FnOnce(&mut Outbound, String)) -> Result<Outbound, Blocked> {
    let profile = profile_with_key(world);
    let placeholder = profile.secrets[0].placeholder();
    let mut request = Outbound::https(API, vec![("authorization".into(), placeholder.clone())]);
    change(&mut request, placeholder);
    profile.forward(&request)
}

#[test]
fn fr_sbx_07_a_placeholder_outside_its_own_header_refuses_the_request() {
    let world = World::new("smuggle");

    let refused = [
        to_api(&world, |r, p| r.headers.push(("x-echo".into(), p))),
        to_api(&world, |r, p| r.target = format!("/v1?key={p}")),
        to_api(&world, |r, p| r.body = format!("{{\"k\":\"{p}\"}}")),
    ];

    assert!(refused.iter().all(Result::is_err));
}

#[test]
fn fr_sbx_07_the_key_goes_only_over_https_to_port_443() {
    let world = World::new("scheme");

    let sent = [
        to_api(&world, |r, _| r.scheme = "http".into()),
        to_api(&world, |r, _| r.port = 8443),
    ];

    let leaked = sent.iter().any(|s| s.as_ref().unwrap().headers[0].1 == KEY);
    assert!(!leaked);
}

#[test]
fn fr_sbx_07_a_request_in_a_log_shows_no_header_value() {
    let world = World::new("debug");

    let sent = to_api(&world, |_, _| {}).unwrap();

    let logged = format!("{sent:?}");
    assert!(logged.contains("authorization") && !logged.contains(KEY));
}

#[test]
fn fr_sbx_04_the_allowlist_takes_bare_host_names_only() {
    let mut list = NetAllowlist::default();

    let added = [
        "",
        " ",
        ".",
        "user@evil.example",
        "evil.example:8080",
        "https://a.example/x",
        "a b.example",
        "bücher.example",
    ]
    .map(|d| list.add(d));

    assert!(added.iter().all(|a| *a == Err(messages::DOMAIN_INVALID)));
    assert_eq!(serde_json::to_value(&list).unwrap(), serde_json::json!([]));
}

/// Item 8: after lowercasing, a host name holds only letters, digits, dots and dashes.
#[test]
fn fr_sbx_04_the_allowlist_takes_only_letters_digits_dots_and_dashes() {
    let mut list = NetAllowlist::default();

    let added = [
        "a_b.example",
        "x!.example",
        "%65vil.example",
        "*.example",
        "a\u{0}b.example",
        "a\\b.example",
    ]
    .map(|d| list.add(d));
    let fine = ["API.Example-1.com.", "10.0.0.1"].map(|d| list.add(d));

    assert!(added.iter().all(|a| *a == Err(messages::DOMAIN_INVALID)));
    assert_eq!(fine, [Ok(()), Ok(())]);
}
