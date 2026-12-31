use super::archive::connection;
use super::usage::usage;
use super::*;

const HERE: &str = "0198a000-0000-7000-8000-000000000001";
const OTHER: &str = "0198a000-0000-7000-8000-000000000002";
const PRICE: ModelPrice = ModelPrice {
    in_micros: 1_500_000,
    out_micros: 0,
};

fn open(name: &str) -> (TempDir, MemoryStore, Store) {
    let dir = TempDir::new(name);
    let secrets = MemoryStore::default();
    let store = Store::open(&dir.db(), &secrets).unwrap();
    store.insert_connection(&connection(HERE, "a")).unwrap();
    store.insert_connection(&connection(OTHER, "b")).unwrap();
    (dir, secrets, store)
}

fn prices(store: &Store, id: &str) -> Vec<(String, ModelPrice)> {
    let found = store.model_prices(id).unwrap();
    found.into_iter().map(|p| (p.model, p.price)).collect()
}

#[test]
fn fr_mdl_03_a_price_set_by_the_user_survives_a_restart_and_is_cleared_again() {
    let (dir, secrets, store) = open("price");
    let dearer = ModelPrice {
        in_micros: 2,
        out_micros: 3,
    };
    store.set_model_price(HERE, "m", Some(&dearer)).unwrap();
    store.set_model_price(HERE, "m", Some(&PRICE)).unwrap();
    drop(store);

    let store = Store::open(&dir.db(), &secrets).unwrap();

    assert_eq!(prices(&store, HERE), [("m".to_string(), PRICE)]);
    assert!(prices(&store, OTHER).is_empty());
    store.set_model_price(HERE, "m", None).unwrap();
    assert!(prices(&store, HERE).is_empty());
}

#[test]
fn fr_mdl_03_a_price_no_screen_could_send_is_refused() {
    let (_dir, _secrets, store) = open("price-bad");
    let long = "m".repeat(257);
    // SQLite counts the characters of a text only up to its first NUL.
    let hidden = format!("m\0{}", "x".repeat(1024));
    for (id, model, in_micros, out_micros) in [
        (HERE, "m", -1, 0),
        (HERE, "m", 0, 10_000_000_001),
        (HERE, "", 1, 1),
        (HERE, long.as_str(), 1, 1),
        (HERE, hidden.as_str(), 1, 1),
        ("nobody", "m", 1, 1),
    ] {
        let price = ModelPrice {
            in_micros,
            out_micros,
        };
        let refused = store.set_model_price(id, model, Some(&price));
        assert_eq!(refused, Err(StoreError::InvalidRecord), "{id} {model}");
    }
    assert!(prices(&store, HERE).is_empty());
}

#[test]
fn fr_mdl_03_a_price_goes_with_its_connection() {
    let (_dir, _secrets, store) = open("price-gone");
    store.set_model_price(HERE, "m", Some(&PRICE)).unwrap();

    store.delete_connection(HERE).unwrap();

    assert!(prices(&store, HERE).is_empty());
}

#[test]
fn fr_mdl_03_a_past_record_keeps_its_cost_when_a_price_changes() {
    let (_dir, _secrets, store) = open("price-past");
    store.add_usage(&usage("c1", "A")).unwrap();
    let before = store.usage_requests(10).unwrap();

    store.set_model_price(HERE, "A", Some(&PRICE)).unwrap();

    assert_eq!(store.usage_requests(10).unwrap(), before);
    assert!(before[0].cost_usd_micros.is_some());
}
