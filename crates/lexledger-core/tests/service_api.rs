use lexledger_core::service::Core;
use serde_json::{json, Value};

fn call(core: &mut Core, method: &str, params: Value) -> Value {
    let raw = core.call_json(&json!({"apiVersion":1,"method":method,"params":params}).to_string());
    serde_json::from_str(&raw).unwrap()
}

fn ok(core: &mut Core, method: &str, params: Value) -> Value {
    let response = call(core, method, params);
    assert_eq!(response["ok"], true, "{method}: {response}");
    response["result"].clone()
}

fn rows(core: &mut Core, book: &str) -> Value {
    ok(core, "query_words", json!({"bookId":book}))["rows"].clone()
}

fn start(core: &mut Core, book: &str, mode: &str) -> Value {
    ok(
        core,
        "start_session",
        json!({"bookId":book,"mode":mode,"nowMs":1700000000000_i64,
        "timezoneOffsetMinutes":0,"minIntervalDays":0,"seed":42}),
    )
}

fn window(core: &mut Core, session: &Value) -> Value {
    ok(
        core,
        "get_session_window",
        json!({"sessionId":session["id"]}),
    )["rows"]
        .clone()
}

#[test]
fn versioned_api_preserves_shared_personal_and_study_state() {
    let dir = tempfile::tempdir().unwrap();
    let user = dir.path().join("user.db");
    let lexicon = dir.path().join("lexicon.db");
    let mut core = Core::open(&user, &lexicon).unwrap();
    assert_eq!(ok(&mut core, "list_books", json!({}))["books"], json!([]));
    let entries = json!([{"word":"apple","meaning":"苹果"},{"word":"book"},{"word":"water"},{"word":"river"}]);
    let first = ok(
        &mut core,
        "import_book",
        json!({"name":"第一册","entries":entries}),
    )["bookId"]
        .as_str()
        .unwrap()
        .to_owned();
    let second = ok(
        &mut core,
        "import_book",
        json!({"name":"第二册","entries":[{"word":"apple"}]}),
    )["bookId"]
        .as_str()
        .unwrap()
        .to_owned();
    assert_eq!(
        ok(&mut core, "list_books", json!({}))["books"]
            .as_array()
            .unwrap()
            .len(),
        2
    );
    let a = rows(&mut core, &first)[0].clone();
    let b = rows(&mut core, &second)[0].clone();
    assert_eq!(a["globalId"], b["globalId"]);
    assert_ne!(a["wordId"], b["wordId"]);
    ok(
        &mut core,
        "set_personal",
        json!({"wordKey":a["wordKey"],"field":"note","value":"共享笔记"}),
    );
    for book in [&first, &second] {
        assert_eq!(rows(&mut core, book)[0]["note"], "共享笔记");
    }
    let main = start(&mut core, &first, "main");
    let tasks = window(&mut core, &main);
    assert_eq!(tasks.as_array().unwrap().len(), 4);
    assert!(tasks[0]["word"]["meaning"].is_null());
    let sid = main["id"].clone();
    let task = tasks[0]["taskId"].clone();
    let answer = json!({"sessionId":sid,"taskId":task,"ok":false,"atMs":1700000000000_i64});
    let state = ok(&mut core, "answer", answer.clone());
    assert_eq!(state["remaining"], 4);
    assert_eq!(ok(&mut core, "answer", answer.clone())["completed"], 1);
    let mut conflict = answer;
    conflict["ok"] = json!(true);
    assert_eq!(
        call(&mut core, "answer", conflict)["error"]["code"],
        "answer_conflict"
    );
    let state = ok(
        &mut core,
        "correct_answer",
        json!({"sessionId":sid,"answerId":task,"ok":true}),
    );
    assert_eq!(state["remaining"], 3);
    assert_eq!(rows(&mut core, &first)[0]["history"][0]["ok"], true);
    assert_eq!(rows(&mut core, &second)[0]["history"], json!([]));
    let next = window(&mut core, &state);
    let next_task = next[2]["taskId"].clone();
    assert_eq!(
        call(
            &mut core,
            "answer",
            json!({"sessionId":sid,"taskId":next_task,"ok":true,"atMs":1700000000000_i64})
        )["error"]["code"],
        "stale_task"
    );
    ok(
        &mut core,
        "answer",
        json!({"sessionId":sid,"taskId":next[1]["taskId"],"ok":false,"atMs":1700000000000_i64}),
    );
    let retry_state = ok(&mut core, "get_session", json!({"sessionId":sid}));
    assert_eq!(retry_state["remaining"], 3);
    let retry_rows = window(&mut core, &retry_state);
    assert!(retry_rows
        .as_array()
        .unwrap()
        .iter()
        .any(|r| r["practice"] == true));
    // Cut is global and excludes the word from future sessions.
    ok(
        &mut core,
        "set_cut",
        json!({"wordKey":a["wordKey"],"cut":true}),
    );
    let shuffled = start(&mut core, &first, "shuffled");
    let shuffled_rows = window(&mut core, &shuffled);
    assert_eq!(shuffled_rows.as_array().unwrap().len(), 1);
    assert_ne!(shuffled_rows[0]["word"]["wordKey"], a["wordKey"]);
    assert_eq!(
        call(&mut core, "get_session", json!({"sessionId":sid}))["error"]["code"],
        "stale_session"
    );
    ok(
        &mut core,
        "answer",
        json!({"sessionId":shuffled["id"],"taskId":shuffled_rows[0]["taskId"],"ok":false,"atMs":1700000000000_i64}),
    );
    let back = start(&mut core, &first, "main");
    let back_rows = window(&mut core, &back);
    assert!(back_rows
        .as_array()
        .unwrap()
        .iter()
        .any(|r| r["practice"] == true));
    let seed_one = start(&mut core, &first, "shuffled");
    let order_one: Vec<_> = window(&mut core, &seed_one)
        .as_array()
        .unwrap()
        .iter()
        .map(|r| r["word"]["wordKey"].clone())
        .collect();
    let seed_two = start(&mut core, &first, "shuffled");
    let order_two: Vec<_> = window(&mut core, &seed_two)
        .as_array()
        .unwrap()
        .iter()
        .map(|r| r["word"]["wordKey"].clone())
        .collect();
    assert_eq!(order_one, order_two);
    assert_eq!(
        serde_json::from_str::<Value>(
            &core.call_json(r#"{"apiVersion":2,"method":"list_books","params":{}}"#)
        )
        .unwrap()["error"]["code"],
        "unsupported_version"
    );
    drop(core);
    let mut reopened = Core::open(&user, &lexicon).unwrap();
    assert_eq!(rows(&mut reopened, &first)[0]["note"], "共享笔记");
    assert_eq!(rows(&mut reopened, &second)[0]["cut"], true);
    assert_eq!(rows(&mut reopened, &first)[0]["history"][0]["ok"], true);
    assert_eq!(
        call(
            &mut reopened,
            "get_session",
            json!({"sessionId":seed_two["id"]})
        )["error"]["code"],
        "stale_session"
    );
}
