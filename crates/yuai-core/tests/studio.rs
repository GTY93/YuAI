use yuai_core::{db::Store, models::NewVersion};
#[test]
fn branch_edit_delete_and_isolation() {
    let mut db = Store::open_in_memory().unwrap();
    let c = db.create_conversation(None, None, "test").unwrap();
    assert!(c.id.starts_with("temp:"));
    let q = db
        .add_message(&c.id, "user", &NewVersion::text_user("question"))
        .unwrap();
    let a = db
        .add_message(&c.id, "assistant", &NewVersion::text_user("answer"))
        .unwrap();
    let fork = db.fork_chat(&c.id, &a.id, false).unwrap();
    let edit = db.fork_chat(&c.id, &q.id, true).unwrap();
    assert_eq!(edit.draft, "question");
    assert!(db.get_messages(&edit.id).unwrap().is_empty());
    assert!(db.remove_turn(&fork.id, &q.id).is_err());
    db.remove_turn(&c.id, &q.id).unwrap();
    assert!(db.get_messages(&c.id).unwrap().is_empty());
    assert_eq!(db.get_messages(&fork.id).unwrap().len(), 2);
    assert!(Store::open_in_memory()
        .unwrap()
        .get_conversation(&c.id)
        .is_err());
}
