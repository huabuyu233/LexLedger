use lexledger_core::service::Core;
use serde_json::{json, Value};
use uuid::Uuid;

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

fn import(core: &mut Core, title: &str, note: &str) -> String {
    ok(
        core,
        "import_book",
        json!({"name":title,"entries":[{"word":"apple","note":note}]}),
    )["bookId"]
        .as_str()
        .unwrap()
        .to_owned()
}

fn word(core: &mut Core, book: &str) -> Value {
    ok(core, "query_words", json!({"bookId":book}))["rows"][0].clone()
}

fn personal(core: &mut Core, field: &str, value: &str) {
    ok(
        core,
        "set_personal",
        json!({"wordKey":"apple","field":field,"value":value}),
    );
}

#[test]
fn profiles_share_lexicon_and_isolate_personal_state_and_sessions() {
    let dir = tempfile::tempdir().unwrap();
    let user = dir.path().join("user.db");
    let lexicon = dir.path().join("lexicon.db");
    let mut a = Core::open(&user, &lexicon).unwrap();
    let initial = ok(&mut a, "list_profiles", json!({}));
    let a_id = initial["active"].as_str().unwrap().to_owned();
    assert!(Uuid::parse_str(&a_id).is_ok());
    assert_eq!(initial["profiles"].as_array().unwrap().len(), 1);
    assert_eq!(initial["profiles"][0]["id"], a_id);

    let requested_id = "3b01c222-87c8-4c22-8a97-0a0bd323ad7a";
    let created = ok(
        &mut a,
        "create_profile",
        json!({"name":"用户 B","profileId":requested_id}),
    );
    assert_eq!(created["id"], requested_id);
    assert_eq!(created["name"], "用户 B");
    let profiles = ok(&mut a, "list_profiles", json!({}));
    assert_eq!(profiles["active"], a_id);
    assert_eq!(profiles["profiles"].as_array().unwrap().len(), 2);

    let a_book = import(&mut a, "A 的词书", "A 导入的助记");
    let a_word = word(&mut a, &a_book);
    assert_eq!(a_word["note"], "A 导入的助记");
    let builtin_meaning = a_word["meaning"].clone();
    assert!(builtin_meaning.as_str().is_some_and(|s| !s.is_empty()));
    personal(&mut a, "definition", "A 的释义");
    ok(
        &mut a,
        "set_star",
        json!({"bookId":a_book,"wordId":a_word["wordId"],"starred":true}),
    );

    // Both cores read the same built-in lexicon while using separate user databases.
    let mut b = Core::open(&user, &lexicon).unwrap();
    let session = ok(
        &mut b,
        "start_session",
        json!({"bookId":a_book,"nowMs":1700000000000_i64,"timezoneOffsetMinutes":0}),
    );
    let selected = ok(&mut b, "select_profile", json!({"profileId":requested_id}));
    assert_eq!(selected, created);
    assert_eq!(
        call(&mut b, "get_session", json!({"sessionId":session["id"]}))["error"]["code"],
        "stale_session"
    );
    assert_eq!(ok(&mut b, "list_books", json!({}))["books"], json!([]));
    // Starting the session wrote A's settings from the second connection.
    // Reopen A to refresh its optimistic revision before writing again.
    drop(a);
    let mut a = Core::open(&user, &lexicon).unwrap();
    let b_book = import(&mut b, "B 的词书", "B 导入的助记");
    let b_word = word(&mut b, &b_book);
    assert_eq!(b_word["globalId"], a_word["globalId"]);
    assert_eq!(b_word["note"], "B 导入的助记");
    assert_eq!(b_word["meaning"], builtin_meaning);
    assert_eq!(b_word["star"], false);
    personal(&mut b, "definition", "B 的释义");
    ok(
        &mut b,
        "set_star",
        json!({"bookId":b_book,"wordId":b_word["wordId"],"starred":true}),
    );

    personal(&mut a, "note", "");
    let a_second = import(&mut a, "A 再导入", "不应恢复的助记");
    assert_eq!(word(&mut a, &a_book)["note"], "");
    assert_eq!(word(&mut a, &a_second)["note"], "");
    ok(
        &mut a,
        "set_star",
        json!({"bookId":a_book,"wordId":a_word["wordId"],"starred":false}),
    );
    assert_eq!(word(&mut a, &a_book)["meaning"], "A 的释义");
    assert_eq!(word(&mut a, &a_book)["star"], false);
    assert_eq!(word(&mut b, &b_book)["note"], "B 导入的助记");
    assert_eq!(word(&mut b, &b_book)["meaning"], "B 的释义");
    assert_eq!(word(&mut b, &b_book)["star"], true);

    drop(a);
    drop(b);
    let mut reopened = Core::open(&user, &lexicon).unwrap();
    assert_eq!(
        ok(&mut reopened, "list_profiles", json!({}))["active"],
        a_id
    );
    assert_eq!(word(&mut reopened, &a_book)["note"], "");
    assert_eq!(word(&mut reopened, &a_book)["meaning"], "A 的释义");
    assert_eq!(word(&mut reopened, &a_book)["star"], false);
    ok(
        &mut reopened,
        "select_profile",
        json!({"profileId":requested_id}),
    );
    assert_eq!(word(&mut reopened, &b_book)["note"], "B 导入的助记");
    assert_eq!(word(&mut reopened, &b_book)["meaning"], "B 的释义");
    assert_eq!(word(&mut reopened, &b_book)["star"], true);
    ok(&mut reopened, "select_profile", json!({"profileId":a_id}));
    assert_eq!(word(&mut reopened, &a_second)["note"], "");
    let book = ok(
        &mut reopened,
        "import_book",
        json!({"name":"来源顺序","entries":[{"word":"water","phonetic":"original-ipa","meaning":"原书释义"}]}),
    );
    let w = word(&mut reopened, book["bookId"].as_str().unwrap());
    assert_eq!(w["meaning"], "原书释义");
    assert_eq!(w["phonetic"], "original-ipa");
    assert_eq!(w["label"], "原");
    assert_eq!(w["note"], "");
}
