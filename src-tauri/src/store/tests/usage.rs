use super::super::migrations::{migrate, MIGRATIONS};
use super::super::{BrainDecision, ContextPart, MaskCount, NewUsage, TraceInput};
use super::*;

pub fn usage(conversation_id: &str, model: &str) -> NewUsage {
    NewUsage {
        kind: "chat".into(),
        conversation_id: Some(conversation_id.into()),
        turn_id: None,
        message_id: None,
        route_id: Some(format!("route-{model}")),
        route_label: "yolo1".into(),
        model_label: model.into(),
        tokens_in: Some(1_000),
        tokens_out: Some(500),
        estimated: false,
        price_in_micros: Some(3_000_000),
        price_out_micros: Some(15_000_000),
        ttft_ms: Some(400),
        total_ms: Some(2_000),
        status: "ok".into(),
        error_code: None,
    }
}

fn open(name: &str) -> (TempDir, Store) {
    let dir = TempDir::new(name);
    let store = Store::open(&dir.db(), &MemoryStore::default()).unwrap();
    (dir, store)
}

#[test]
fn fr_obs_01_tc_obs_001_ten_requests_keep_model_route_tokens_cost_ttft_and_total() {
    let (_dir, store) = open("obs001");
    for i in 0..10 {
        store
            .add_usage(&usage("c1", ["A", "B", "C"][i % 3]))
            .unwrap();
    }

    let rows = store.usage_requests(100).unwrap();

    assert_eq!(rows.len(), 10);
    for r in rows {
        assert!(!r.model_label.is_empty() && r.route_label == "yolo1" && r.route_id.is_some());
        assert_eq!((r.tokens_in, r.tokens_out), (Some(1_000), Some(500)));
        assert_eq!(r.cost_usd_micros, Some(10_500));
        assert_eq!((r.ttft_ms, r.total_ms), (Some(400), Some(2_000)));
    }
}

#[test]
fn fr_obs_01_a_model_without_a_price_costs_unknown_and_never_zero() {
    let (_dir, store) = open("noprice");
    store
        .add_usage(&NewUsage {
            price_out_micros: None,
            ..usage("c1", "A")
        })
        .unwrap();

    assert_eq!(store.usage_requests(1).unwrap()[0].cost_usd_micros, None);
    assert_eq!(store.cost_by_model("c1").unwrap()[0].unknown_cost, 1);
}

#[test]
fn fr_brain_01_calls_of_mini_brain_are_not_among_the_requests() {
    let (_dir, store) = open("nobrain");
    for kind in ["chat", "chat", "brain", "brain"] {
        store
            .add_usage(&NewUsage {
                kind: kind.into(),
                price_in_micros: (kind == "brain").then_some(0),
                price_out_micros: (kind == "brain").then_some(0),
                ..usage("c1", kind)
            })
            .unwrap();
    }

    // The cap is filled by requests the user made, and none of them has a known price.
    for limit in [2, 100] {
        let rows = store.usage_requests(limit).unwrap();
        let shown: Vec<_> = rows
            .iter()
            .map(|r| (r.model_label.as_str(), r.cost_usd_micros))
            .collect();
        assert_eq!(shown, [("chat", None), ("chat", None)]);
    }
}

#[test]
fn fr_obs_07_tc_obs_007_cost_by_model_adds_up_to_every_request() {
    let (_dir, store) = open("obs007");
    for (model, tokens) in [("A", 7), ("B", 11), ("A", 13)] {
        store
            .add_usage(&NewUsage {
                tokens_in: Some(tokens),
                ..usage("c1", model)
            })
            .unwrap();
    }
    store.add_usage(&usage("other", "A")).unwrap();

    let by_model = store.cost_by_model("c1").unwrap();

    let each: i64 = store
        .usage_requests(100)
        .unwrap()
        .iter()
        .filter(|r| r.conversation_id.as_deref() == Some("c1"))
        .filter_map(|r| r.cost_usd_micros)
        .sum();
    assert_eq!(by_model.len(), 2);
    assert_eq!(
        by_model.iter().map(|m| m.cost_usd_micros).sum::<i64>(),
        each
    );
    assert_eq!(by_model.iter().map(|m| m.requests).sum::<i64>(), 3);
}

#[test]
fn fr_obs_07_tc_obs_024_an_empty_conversation_has_no_rows_and_one_message_gives_one() {
    let (_dir, store) = open("obs024");
    assert!(store.cost_by_model("c1").unwrap().is_empty());

    store.add_usage(&usage("c1", "A")).unwrap();
    let rows = store.cost_by_model("c1").unwrap();

    assert_eq!(rows.len(), 1);
    assert_eq!(rows[0].cost_usd_micros, 10_500);
}

#[test]
fn fr_obs_01_usage_records_cannot_be_changed_or_removed() {
    let (_dir, store) = open("appendonly");
    store.add_usage(&usage("c1", "A")).unwrap();

    for sql in [
        "UPDATE usage_records SET cost_usd_micros = 0",
        "UPDATE usage_records SET conversation_id = NULL",
        "DELETE FROM usage_records",
        "INSERT OR REPLACE INTO usage_records SELECT * FROM usage_records",
    ] {
        let error = StoreError::from(store.conn().execute(sql, []).unwrap_err());
        assert_eq!(error, StoreError::AppendOnly, "{sql}");
    }
    assert_eq!(
        store.usage_requests(10).unwrap()[0].cost_usd_micros,
        Some(10_500)
    );
}

#[test]
fn nfr_rel_01_a_version_9_database_migrates_and_keeps_its_rows() {
    let dir = TempDir::new("from9");
    let secrets = MemoryStore::default();
    secrets.set(DB_KEY, &"ab".repeat(32)).unwrap();
    let mut conn = rusqlite::Connection::open(dir.db()).unwrap();
    conn.execute_batch(&format!("PRAGMA key = \"x'{}'\";", "ab".repeat(32)))
        .unwrap();
    migrate(&mut conn, &dir.db(), &MIGRATIONS[..9], 0).unwrap();
    conn.execute_batch(
        "INSERT INTO workspaces (id, name, created_at, updated_at) VALUES ('w', 'w', 0, 0);
         INSERT INTO conversations (id, workspace_id, created_at, updated_at) VALUES ('c', 'w', 0, 0);
         INSERT INTO messages (id, conversation_id, role, origin, content_json, created_at)
           VALUES ('m', 'c', 'user', 'user', '[]', 0);
         INSERT INTO turns (id, conversation_id, user_message_id, started_at) VALUES ('t', 'c', 'm', 0);",
    )
    .unwrap();
    drop(conn);

    let store = Store::open(&dir.db(), &secrets).unwrap();

    assert_eq!(store.conversation_count().unwrap(), 1);
    assert_eq!(store.turn_traces("c").unwrap().len(), 1);
    store.add_usage(&usage("c", "A")).unwrap();
}

#[test]
fn fr_obs_06_tc_obs_006_the_trace_of_a_turn_holds_every_step() {
    let (_dir, store) = open("obs006");
    let conv = new_conversation(&store, "t");
    let message = store
        .append_message(&user_says(&conv, &text_json("q")))
        .unwrap();
    let turn = store.begin_turn(&conv, &message).unwrap();
    store
        .add_usage(&NewUsage {
            turn_id: Some(turn.clone()),
            ..usage(&conv, "A")
        })
        .unwrap();
    let input = TraceInput {
        routing_rule: "auto-route: งานโค้ด".into(),
        destinations: vec!["api.anthropic.com · yolo1".into()],
        context: vec![ContextPart {
            category: "attachments".into(),
            tokens: 900,
            item_count: 1,
        }],
        masking: vec![MaskCount {
            kind: "api_key".into(),
            count: 2,
        }],
        status: "done".into(),
        error_code: None,
    };

    store.save_turn_trace(&turn, &input).unwrap();
    store.save_turn_trace(&turn, &input).unwrap();

    let trace = store.turn_traces(&conv).unwrap().remove(0);
    assert_eq!(trace.routing_rule.as_deref(), Some("auto-route: งานโค้ด"));
    assert_eq!(trace.destinations, input.destinations);
    assert_eq!(trace.context, input.context);
    assert_eq!(trace.masking, input.masking);
    assert_eq!(trace.requests.len(), 1);
    assert_eq!(trace.status, "done");
}

#[test]
fn fr_obs_06_a_masking_kind_outside_the_list_is_refused_so_no_value_can_be_stored_there() {
    let (_dir, store) = open("maskkind");
    let conv = new_conversation(&store, "t");
    let message = store
        .append_message(&user_says(&conv, &text_json("q")))
        .unwrap();
    let turn = store.begin_turn(&conv, &message).unwrap();
    let input = TraceInput {
        routing_rule: "r".into(),
        destinations: vec![],
        context: vec![],
        masking: vec![MaskCount {
            kind: "a-masked-value".into(),
            count: 1,
        }],
        status: "done".into(),
        error_code: None,
    };

    let saved = store.save_turn_trace(&turn, &input);

    assert_eq!(saved, Err(StoreError::InvalidRecord));
    assert_eq!(store.turn_traces(&conv).unwrap()[0].routing_rule, None);
}

#[test]
fn fr_obs_07_the_total_never_overflows_or_fails_whatever_the_table_holds() {
    let (_dir, store) = open("overflow");
    for id in ["a", "b"] {
        store
            .conn()
            .execute(
                "INSERT INTO usage_records (id, kind, conversation_id, route_label, model_label, \
                 cost_usd_micros, created_at) VALUES (?1, 'chat', 'c1', 'r', 'm', ?2, 0)",
                rusqlite::params![id, i64::MAX],
            )
            .unwrap();
    }

    let total = store.cost_by_model("c1").unwrap()[0].cost_usd_micros;

    assert_eq!(total, 1 << 53);
}

#[test]
fn fr_obs_01_a_figure_no_screen_can_show_exactly_is_refused() {
    let (_dir, store) = open("toolarge");

    let saved = store.add_usage(&NewUsage {
        tokens_in: Some((1 << 53) + 1),
        price_in_micros: None,
        ..usage("c1", "A")
    });

    assert_eq!(saved, Err(StoreError::InvalidRecord));
}

#[test]
fn fr_brain_08_brain_times_are_the_newest_calls_that_reached_the_model() {
    let (_dir, store) = open("braintimes");
    let conv = new_conversation(&store, "brain");
    let call = |kind: &str, total_ms: i64, error_code: Option<&str>| {
        let user = store.append_message(&user_says(&conv, "{}")).unwrap();
        let turn_id = store.begin_turn(&conv, &user).unwrap();
        let made = BrainDecision {
            turn_id: turn_id.clone(),
            fallback: "none".into(),
            prompt_versions_json: "{}".into(),
            ..BrainDecision::default()
        };
        store.save_brain_decision(&made, None).unwrap();
        store
            .add_usage(&NewUsage {
                kind: kind.into(),
                turn_id: Some(turn_id),
                total_ms: Some(total_ms),
                error_code: error_code.map(String::from),
                ..usage(&conv, "m")
            })
            .unwrap();
    };
    call("brain", 1, None);
    call("brain", 2, Some("timeout"));
    call("brain", 3, Some("cancelled"));
    call("brain", 4, Some("unreachable"));
    call("chat", 5, None);
    call("brain", 6, None);

    assert_eq!(store.brain_times(100).unwrap(), [6, 2, 1]);
    assert_eq!(store.brain_times(2).unwrap(), [6, 2]);
}
