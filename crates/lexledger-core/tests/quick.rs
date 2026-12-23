use lexledger_core::service::Core;
use serde_json::{json, Value};

fn call(core: &mut Core, method: &str, params: Value) -> Value {
    serde_json::from_str(
        &core.call_json(&json!({"apiVersion":1,"method":method,"params":params}).to_string()),
    )
    .unwrap()
}

fn ok(core: &mut Core, method: &str, params: Value) -> Value {
    let response = call(core, method, params);
    assert_eq!(response["ok"], true, "{method}: {response}");
    response["result"].clone()
}

fn quick(core: &mut Core, book: &str, action: &str) -> Value {
    ok(core, "quick_browse", json!({"bookId":book,"action":action}))
}

fn import(core: &mut Core, name: &str, entries: Value) -> String {
    ok(core, "import_book", json!({"name":name,"entries":entries}))["bookId"]
        .as_str()
        .unwrap()
        .to_owned()
}

#[test]
fn quick_browse_is_ordered_private_and_independent_of_study() {
    let dir = tempfile::tempdir().unwrap();
    let user = dir.path().join("user.db");
    let lexicon = dir.path().join("lexicon.db");
    let mut core = Core::open(&user, &lexicon).unwrap();
    let book = import(
        &mut core,
        "第一册",
        json!([
            {"word":"apple","meaning":"苹果","note":"笔记"},
            {"word":"book","meaning":"书"},
            {"word":"water","meaning":"水"},
            {"word":"river","meaning":"河"}
        ]),
    );
    let other = import(
        &mut core,
        "第二册",
        json!([{"word":"apple"},{"word":"stone"}]),
    );
    let words = ok(&mut core, "query_words", json!({"bookId":book}))["rows"].clone();
    let before = ok(&mut core, "export_data", json!({}))["progress"].clone();

    let first = quick(&mut core, &book, "resume");
    assert_eq!(first["current"]["word"], "apple");
    assert_eq!(first["next"]["word"], "book");
    assert_eq!(first["previous"], Value::Null);
    assert_eq!(first["details"], Value::Null);
    assert!(first["current"].get("meaning").is_none());
    assert!(first["next"].get("meaning").is_none());
    assert_eq!(first["canPrevious"], false);
    assert_eq!(first["canNext"], true);
    assert_eq!(first["index"], 0);
    assert_eq!(
        quick(&mut core, &book, "previous")["current"],
        first["current"]
    );

    let peek = quick(&mut core, &book, "peek");
    assert_eq!(peek["details"]["meaning"], "苹果");
    assert_eq!(peek["details"]["note"], "笔记");
    assert_eq!(peek["details"]["wordId"], words[0]["wordId"]);
    assert_eq!(peek["next"], first["next"]);

    // Cutting a word applies to all books and skips it during navigation.
    ok(
        &mut core,
        "set_cut",
        json!({"wordKey":words[1]["wordKey"],"cut":true}),
    );
    let second = quick(&mut core, &book, "next");
    assert_eq!(second["current"]["word"], "water");
    assert_eq!(second["previous"]["word"], "apple");
    assert_eq!(second["next"]["word"], "river");
    assert_eq!(second["index"], 1);
    assert_eq!(second["total"], 3);
    assert_eq!(second["details"], Value::Null);
    assert_eq!(
        quick(&mut core, &other, "resume")["current"]["word"],
        "apple"
    );
    assert_eq!(
        quick(&mut core, &book, "resume")["current"]["word"],
        "water"
    );

    drop(core);
    let mut core = Core::open(&user, &lexicon).unwrap();
    assert_eq!(
        quick(&mut core, &book, "resume")["current"]["word"],
        "water"
    );
    let last = quick(&mut core, &book, "next");
    assert_eq!(last["current"]["word"], "river");
    assert_eq!(last["canNext"], false);
    assert_eq!(last["next"], Value::Null);
    assert_eq!(quick(&mut core, &book, "next")["current"], last["current"]);
    assert_eq!(
        quick(&mut core, &book, "previous")["current"]["word"],
        "water"
    );
    assert_eq!(
        quick(&mut core, &book, "restart")["current"]["word"],
        "apple"
    );
    assert_eq!(
        quick(&mut core, &other, "resume")["current"]["word"],
        "apple"
    );
    assert_eq!(ok(&mut core, "export_data", json!({}))["progress"], before);
}

#[test]
fn quick_browse_handles_cut_checkpoints_empty_books_and_invalid_requests() {
    let dir = tempfile::tempdir().unwrap();
    let mut core = Core::open(&dir.path().join("user.db"), &dir.path().join("lexicon.db")).unwrap();
    let book = import(
        &mut core,
        "词书",
        json!([{"word":"apple"},{"word":"book"},{"word":"water"}]),
    );
    let words = ok(&mut core, "query_words", json!({"bookId":book}))["rows"].clone();
    quick(&mut core, &book, "resume");
    quick(&mut core, &book, "next");
    ok(
        &mut core,
        "set_cut",
        json!({"wordKey":words[1]["wordKey"],"cut":true}),
    );
    assert_eq!(
        quick(&mut core, &book, "resume")["current"]["word"],
        "water"
    );
    ok(
        &mut core,
        "set_cut",
        json!({"wordKey":words[2]["wordKey"],"cut":true}),
    );
    assert_eq!(
        quick(&mut core, &book, "resume")["current"]["word"],
        "apple"
    );
    ok(
        &mut core,
        "set_cut",
        json!({"wordKey":words[0]["wordKey"],"cut":true}),
    );
    let empty = quick(&mut core, &book, "peek");
    assert_eq!(empty["total"], 0);
    assert_eq!(empty["current"], Value::Null);
    assert_eq!(empty["previous"], Value::Null);
    assert_eq!(empty["next"], Value::Null);
    assert_eq!(empty["details"], Value::Null);
    assert_eq!(empty["index"], Value::Null);
    assert_eq!(empty["canPrevious"], false);
    assert_eq!(empty["canNext"], false);
    let settings = ok(&mut core, "get_settings", json!({}));
    assert!(settings["quick_positions"].is_object());
    assert!(settings["quick_positions"].get(&book).is_none());
    assert_eq!(
        call(
            &mut core,
            "quick_browse",
            json!({"bookId":book,"action":"answer"})
        )["error"]["code"],
        "invalid_request"
    );
    assert_eq!(
        call(
            &mut core,
            "quick_browse",
            json!({"bookId":"missing","action":"resume"})
        )["error"]["code"],
        "not_found"
    );
}
