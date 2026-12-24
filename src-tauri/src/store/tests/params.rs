use super::*;

#[test]
fn fr_mdl_13_tc_mdl_014_params_survive_closing_and_reopening_the_store() {
    let (dir, secrets) = (TempDir::new("params"), MemoryStore::default());
    let store = Store::open(&dir.db(), &secrets).unwrap();
    let workspace = store.create_workspace("w").unwrap();
    let set = store.create_conversation(&workspace, "a").unwrap();
    let untouched = store.create_conversation(&workspace, "b").unwrap();
    store.save_params(&set, r#"{"temperature":0.2}"#).unwrap();
    drop(store);

    let store = Store::open(&dir.db(), &secrets).unwrap();

    assert_eq!(
        store.load_params(&set).unwrap().unwrap(),
        r#"{"temperature":0.2}"#
    );
    assert_eq!(store.load_params(&untouched).unwrap().unwrap(), "{}");
    assert_eq!(store.load_params("missing").unwrap(), None);
}

#[test]
fn fr_mdl_13_params_must_be_a_small_json_object_of_a_real_conversation() {
    let (dir, secrets) = (TempDir::new("params-bad"), MemoryStore::default());
    let store = Store::open(&dir.db(), &secrets).unwrap();
    let workspace = store.create_workspace("w").unwrap();
    let id = store.create_conversation(&workspace, "a").unwrap();
    let big = format!(r#"{{"x":"{}"}}"#, "y".repeat(MAX_PARAMS_BYTES));

    for bad in ["", "not json", "[1]", "1", big.as_str()] {
        assert_eq!(store.save_params(&id, bad), Err(StoreError::InvalidRecord));
    }
    assert_eq!(
        store.save_params("missing", "{}"),
        Err(StoreError::InvalidRecord)
    );
    assert_eq!(store.load_params(&id).unwrap().unwrap(), "{}");
}
