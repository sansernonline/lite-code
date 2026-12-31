use super::super::{ImportMode, NewAttachment};
use super::*;

fn file<'a>(conversation_id: Option<&'a str>, text: &'a str) -> NewAttachment<'a> {
    NewAttachment {
        conversation_id,
        path: "C:/work/a.txt",
        mime: "text/plain",
        size_bytes: text.len() as i64,
        token_estimate: 1,
        text: Some(text),
        data_base64: None,
        is_local_only: false,
    }
}

fn question(id: &str) -> String {
    format!(
        r#"[{{"type":"attachment","attachmentId":"{id}","name":"a.txt","mime":"text/plain","tokens":1}}]"#
    )
}

fn store(name: &str) -> (TempDir, Store) {
    let dir = TempDir::new(name);
    let store = Store::open(&dir.db(), &MemoryStore::default()).unwrap();
    (dir, store)
}

#[test]
fn fr_ctx_09_tc_ctx_009_a_new_chats_file_is_taken_by_its_first_question_and_kept_whole() {
    let (_dir, s) = store("att-take");
    let text = "บรรทัด\n".repeat(1000);
    let id = s.add_attachment(&file(None, &text)).unwrap();
    let chat = new_conversation(&s, "one");

    s.start_turn(&chat, &question(&id)).unwrap();

    assert_eq!(s.attachment_text(&id).unwrap(), text);
    assert_eq!(
        s.attachment(&id).unwrap().unwrap().conversation_id,
        Some(chat)
    );
}

#[test]
fn fr_ctx_09_a_question_cannot_name_a_missing_file_or_one_of_another_chat() {
    let (_dir, s) = store("att-foreign");
    let (one, two) = (new_conversation(&s, "one"), new_conversation(&s, "two"));
    let id = s.add_attachment(&file(Some(&one), "x")).unwrap();
    let missing = "0198a000-0000-7000-8000-00000000ffff";

    assert!(s.start_turn(&two, &question(&id)).is_err());
    assert!(s.start_turn(&one, &question(missing)).is_err());
    assert!(s.chat_messages(&one).unwrap().is_empty() && s.chat_messages(&two).unwrap().is_empty());
}

#[test]
fn fr_ctx_09_only_an_unsent_file_is_removed_and_the_next_start_drops_those() {
    let (_dir, s) = store("att-remove");
    let chat = new_conversation(&s, "one");
    let sent = s.add_attachment(&file(Some(&chat), "x")).unwrap();
    let waiting = s.add_attachment(&file(None, "y")).unwrap();
    let left = s.add_attachment(&file(None, "z")).unwrap();
    s.start_turn(&chat, &question(&sent)).unwrap();

    s.remove_attachment(&sent).unwrap();
    s.remove_attachment(&waiting).unwrap();
    s.recover_interrupted().unwrap();

    assert!(s.attachment(&sent).unwrap().is_some());
    assert_eq!(s.attachment(&waiting).unwrap(), None);
    assert_eq!(s.attachment(&left).unwrap(), None);
    assert_eq!(s.attachment_text(&left).unwrap(), "");
}

#[test]
fn fr_ctx_09_deleting_a_chat_deletes_its_files() {
    let (_dir, s) = store("att-chat-gone");
    let chat = new_conversation(&s, "one");
    let id = s.add_attachment(&file(None, "x")).unwrap();
    s.start_turn(&chat, &question(&id)).unwrap();

    let sql = "DELETE FROM conversations WHERE id = ?1";
    s.conn().execute(sql, [&chat]).unwrap();

    assert_eq!(s.attachment(&id).unwrap(), None);
    assert_eq!(s.attachment_text(&id).unwrap(), "");
}

#[test]
fn fr_exec_12_fr_ctx_09_a_question_with_a_file_marks_its_chat_as_having_read_outside_content() {
    let (_dir, s) = store("att-mark");
    let chat = new_conversation(&s, "one");
    let id = s.add_attachment(&file(None, "x")).unwrap();
    s.start_turn(&chat, r#"[{"type":"text","text":"q"}]"#)
        .unwrap();
    assert!(!s.has_outside_content(&chat).unwrap());

    s.start_turn(&chat, &question(&id)).unwrap();

    assert!(s.has_outside_content(&chat).unwrap());
}

/// What another app gets of a chat with one attached file, after `change` was made to the rows.
fn imported(name: &str, change: &str) -> (TempDir, Store, Result<()>) {
    let (dir, from) = store(&format!("{name}-from"));
    let chat = new_conversation(&from, "one");
    new_conversation(&from, "two");
    let id = from.add_attachment(&file(None, "x")).unwrap();
    from.start_turn(&chat, &question(&id)).unwrap();
    from.conn().execute_batch(change).unwrap();
    let archive = dir.0.join("all.jsonl");
    from.export_archive(&archive).unwrap();

    let (to_dir, to) = store(name);
    let result = super::archive::import(&to, &archive, ImportMode::Merge).map(|_| ());
    (to_dir, to, result)
}

fn column(s: &Store, name: &str) -> String {
    let sql = format!("SELECT CAST({name} AS TEXT) FROM attachments");
    s.conn().query_row(&sql, [], |r| r.get(0)).unwrap()
}

#[test]
fn fr_data_02_fr_ctx_09_an_archive_brings_no_place_on_disk_but_only_a_files_name() {
    for (n, path) in [r"\\host\share\a.txt", "//host/share/a.txt", "C:/work/a.txt"]
        .iter()
        .enumerate()
    {
        let change = format!("UPDATE attachments SET path = '{path}'");
        let (_dir, to, result) = imported(&format!("att-unc-{n}"), &change);

        result.unwrap();
        assert_eq!(column(&to, "path"), "a.txt");
    }
}

#[test]
fn fr_data_02_fr_fs_13_a_local_only_file_is_still_one_after_an_import() {
    let change = "UPDATE attachments SET is_local_only = 1";

    let (_dir, to, result) = imported("att-carried", change);

    result.unwrap();
    assert_eq!(column(&to, "is_local_only"), "1");
}

#[test]
fn fr_data_02_fr_ctx_09_a_file_of_another_chat_or_over_the_limit_refuses_the_archive() {
    let cases = [
        (
            "chat",
            "UPDATE attachments SET conversation_id = (SELECT id FROM conversations WHERE title = 'two')",
        ),
        ("size", "UPDATE attachments SET size_bytes = 20971521"),
        (
            "text",
            "UPDATE attachment_chunks SET text = hex(zeroblob(16000000))",
        ),
        (
            "image",
            "DELETE FROM attachment_chunks; \
             UPDATE attachments SET mime = 'image/png', data_base64 = hex(zeroblob(14000000))",
        ),
    ];
    for (name, change) in cases {
        let (_dir, to, result) = imported(&format!("att-hostile-{name}"), change);

        assert_eq!(result, Err(StoreError::InvalidArchive), "{name}");
        assert_eq!(to.conversations().unwrap().len(), 0, "{name}");
    }
}
