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
    // Nobody has graduated yet, so shuffled review is empty. Starting it
    // still invalidates the earlier main session.
    assert!(shuffled_rows.as_array().unwrap().is_empty());
    assert_eq!(
        call(&mut core, "get_session", json!({"sessionId":sid}))["error"]["code"],
        "stale_session"
    );
    ok(
        &mut core,
        "end_session",
        json!({"sessionId":shuffled["id"]}),
    );
    let back = start(&mut core, &first, "main");
    let back_rows = window(&mut core, &back);
    assert!(back_rows
        .as_array()
        .unwrap()
        .iter()
        .any(|r| r["practice"] == true));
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
            json!({"sessionId":back["id"]})
        )["error"]["code"],
        "stale_session"
    );
}

#[test]
fn reset_and_delete_book_only_touch_that_books_progress() {
    let dir = tempfile::tempdir().unwrap();
    let user = dir.path().join("user.db");
    let lexicon = dir.path().join("lexicon.db");
    let mut core = Core::open(&user, &lexicon).unwrap();
    let first = ok(
        &mut core,
        "import_book",
        json!({"name":"第一册","entries":[{"word":"apple","meaning":"苹果"},{"word":"book","meaning":"书"}]}),
    )["bookId"]
        .as_str()
        .unwrap()
        .to_owned();
    let second = ok(
        &mut core,
        "import_book",
        json!({"name":"第二册","entries":[{"word":"apple","meaning":"苹果"},{"word":"water","meaning":"水"}]}),
    )["bookId"]
        .as_str()
        .unwrap()
        .to_owned();
    let first_apple = rows(&mut core, &first)[0].clone();
    let second_apple = rows(&mut core, &second)[0].clone();
    ok(
        &mut core,
        "set_personal",
        json!({"wordKey":first_apple["wordKey"],"field":"note","value":"共享助记"}),
    );
    ok(
        &mut core,
        "set_star",
        json!({"bookId":first,"wordId":first_apple["wordId"],"starred":true}),
    );
    ok(
        &mut core,
        "set_star",
        json!({"bookId":second,"wordId":second_apple["wordId"],"starred":true}),
    );
    let first_session = start(&mut core, &first, "main");
    let first_task = window(&mut core, &first_session)[0]["taskId"].clone();
    ok(
        &mut core,
        "answer",
        json!({"sessionId":first_session["id"],"taskId":first_task,"ok":false,"atMs":1700000000000_i64}),
    );
    ok(
        &mut core,
        "end_session",
        json!({"sessionId":first_session["id"]}),
    );
    ok(
        &mut core,
        "quick_browse",
        json!({"bookId":first,"action":"resume"}),
    );
    let reset = ok(&mut core, "reset_book", json!({"bookId":first}));
    assert_eq!(reset["reset"], true);
    let reset_rows = rows(&mut core, &first);
    assert!(reset_rows.as_array().unwrap().iter().all(|row| {
        row["star"] == false
            && row["history"].as_array().unwrap().is_empty()
            && row["card"].is_null()
    }));
    assert_eq!(reset_rows[0]["note"], "共享助记");
    let plan = ok(
        &mut core,
        "plan_study",
        json!({"bookId":first,"nowMs":1700000000000_i64,"timezoneOffsetMinutes":0}),
    );
    assert_eq!(plan["due"], 0);
    assert_eq!(plan["fresh"], 2);
    let quick = ok(
        &mut core,
        "quick_browse",
        json!({"bookId":first,"action":"peek"}),
    );
    assert_eq!(quick["index"], 0);
    let second_rows = rows(&mut core, &second);
    assert_eq!(second_rows[0]["star"], true);
    assert_eq!(second_rows[0]["note"], "共享助记");
    ok(&mut core, "select_book", json!({"bookId":first}));
    let deleted = ok(&mut core, "delete_book", json!({"bookId":first}));
    assert_eq!(deleted["deleted"], true);
    let listed = ok(&mut core, "list_books", json!({}));
    let books = listed["books"].as_array().unwrap();
    assert_eq!(books.len(), 1);
    assert_eq!(books[0]["id"], second);
    let settings = ok(&mut core, "get_settings", json!({}));
    assert_eq!(settings["active"], second);
    assert!(settings["quick_positions"]
        .as_object()
        .unwrap()
        .get(&first)
        .is_none());
    assert_eq!(
        call(&mut core, "query_words", json!({"bookId":first}))["error"]["code"],
        "not_found"
    );
    assert_eq!(
        call(&mut core, "delete_book", json!({"bookId":first}))["error"]["code"],
        "not_found"
    );
    assert_eq!(rows(&mut core, &second)[0]["note"], "共享助记");
}

#[test]
fn any_unlocked_answer_in_session_can_be_corrected() {
    let dir = tempfile::tempdir().unwrap();
    let user = dir.path().join("user.db");
    let lexicon = dir.path().join("lexicon.db");
    let mut core = Core::open(&user, &lexicon).unwrap();
    let entries: Vec<Value> = (0..10)
        .map(|i| json!({"word": format!("word{i:02}"), "meaning": format!("词{i}")}))
        .collect();
    let book = ok(
        &mut core,
        "import_book",
        json!({"name":"回看","entries":entries}),
    )["bookId"]
        .as_str()
        .unwrap()
        .to_owned();
    let main = start(&mut core, &book, "main");
    let sid = main["id"].clone();
    for i in 0..8_i64 {
        let state = ok(&mut core, "get_session", json!({"sessionId":sid}));
        let all = window(&mut core, &state);
        let active = all
            .as_array()
            .unwrap()
            .iter()
            .find(|row| row["state"] == "active")
            .expect("active row");
        let task = active["taskId"].clone();
        // First answer is wrong (which inserts a retry task later in the queue);
        // the following seven answers are right.
        ok(
            &mut core,
            "answer",
            json!({"sessionId":sid,"taskId":task,"ok":i != 0,"atMs":1700000000000_i64 + i * 60_000}),
        );
    }
    let state = ok(&mut core, "get_session", json!({"sessionId":sid}));
    assert_eq!(state["completed"], 8);
    let oldest = ok(
        &mut core,
        "get_session_window",
        json!({"sessionId":sid,"offset":0,"limit":1}),
    );
    let row0 = &oldest["rows"][0];
    assert_eq!(row0["state"], "answered");
    assert_eq!(row0["ok"], false);
    // The first answer is more than six rows behind the tail, but it is still
    // part of this session and must remain correctable.
    assert_eq!(row0["canCorrect"], true);
    let answer_id = row0["answerId"].clone();
    let corrected = ok(
        &mut core,
        "correct_answer",
        json!({"sessionId":sid,"answerId":answer_id,"ok":true}),
    );
    assert_eq!(corrected["completed"], 8);
    let oldest_after = ok(
        &mut core,
        "get_session_window",
        json!({"sessionId":sid,"offset":0,"limit":1}),
    );
    assert_eq!(oldest_after["rows"][0]["ok"], true);
    let book_rows = rows(&mut core, &book);
    let first_word = book_rows
        .as_array()
        .unwrap()
        .iter()
        .find(|row| row["word"] == "word00")
        .unwrap();
    assert_eq!(first_word["history"][0]["ok"], true);
    // Cutting a word still locks its in-session answers.
    ok(
        &mut core,
        "set_cut",
        json!({"wordKey":first_word["wordKey"],"cut":true}),
    );
    let blocked = call(
        &mut core,
        "correct_answer",
        json!({"sessionId":sid,"answerId":answer_id,"ok":false}),
    );
    assert_eq!(blocked["error"]["code"], "locked_answer");
}

#[test]
fn correcting_the_first_graduating_answer_recomputes_eligibility() {
    let dir = tempfile::tempdir().unwrap();
    let mut core = Core::open(&dir.path().join("user.db"), &dir.path().join("lexicon.db")).unwrap();
    let book = ok(
        &mut core,
        "import_book",
        json!({"name":"改判","entries":[{"word":"apple"}]}),
    )["bookId"]
        .clone();
    let mut now = 1_700_000_000_000_i64;
    for _ in 0..12 {
        let params = json!({"bookId":book,"nowMs":now,"timezoneOffsetMinutes":0});
        let session = ok(&mut core, "start_session", params.clone());
        let id = &session["currentTaskId"];
        ok(
            &mut core,
            "answer",
            json!({"sessionId":session["id"],"taskId":id,"ok":true,"atMs":now}),
        );
        if ok(&mut core, "plan_study", params.clone())["graduated"] == 1 {
            for correct in [false, true, false] {
                ok(
                    &mut core,
                    "correct_answer",
                    json!({"sessionId":session["id"],"answerId":id,"ok":correct}),
                );
                let plan = ok(&mut core, "plan_study", params.clone());
                assert_eq!(plan["graduated"], u8::from(correct));
                assert_eq!(plan["shuffledNew"], u8::from(correct));
            }
            return;
        }
        ok(&mut core, "end_session", json!({"sessionId":session["id"]}));
        now += rows(&mut core, book.as_str().unwrap())[0]["card"]["scheduled_days"]
            .as_i64()
            .unwrap()
            * 86_400_000
            + 1_000;
    }
    panic!("word never graduated");
}

#[test]
fn shuffled_review_only_covers_graduated_words_and_tracks_separately() {
    let dir = tempfile::tempdir().unwrap();
    let user = dir.path().join("user.db");
    let lexicon = dir.path().join("lexicon.db");
    let mut core = Core::open(&user, &lexicon).unwrap();
    let book = ok(
        &mut core,
        "import_book",
        json!({"name":"毕业册","entries":[{"word":"apple","meaning":"苹果"}]}),
    )["bookId"]
        .as_str()
        .unwrap()
        .to_owned();

    // Ordered study: review on the FSRS due date until the card interval
    // reaches the 7-day graduation threshold.
    let mut now = 1_700_000_000_000_i64;
    let mut scheduled = 0i64;
    for _ in 0..12 {
        let session = ok(
            &mut core,
            "start_session",
            json!({"bookId":book,"mode":"main","nowMs":now,"timezoneOffsetMinutes":0}),
        );
        let rows_now = window(&mut core, &session);
        assert_eq!(rows_now.as_array().unwrap().len(), 1);
        let task = rows_now[0]["taskId"].clone();
        ok(
            &mut core,
            "answer",
            json!({"sessionId":session["id"],"taskId":task,"ok":true,"atMs":now}),
        );
        ok(&mut core, "end_session", json!({"sessionId":session["id"]}));
        scheduled = rows(&mut core, &book)[0]["card"]["scheduled_days"]
            .as_i64()
            .unwrap();
        if scheduled >= 7 {
            break;
        }
        now += scheduled * 86_400_000 + 1_000;
    }
    assert!(
        scheduled >= 7,
        "ordered interval never graduated: {scheduled}"
    );
    let before = rows(&mut core, &book)[0].clone();
    let plan = ok(
        &mut core,
        "plan_study",
        json!({"bookId":book,"nowMs":now,"timezoneOffsetMinutes":0}),
    );
    assert_eq!(plan["graduated"], 1);
    assert_eq!(plan["shuffledNew"], 1);
    assert_eq!(plan["shuffledDue"], 0);
    assert_eq!(plan["shuffledPractice"], 0);

    // First shuffled session: wrong then immediate correction. Both the
    // shuffled card and the shuffled history change; ordered card/history do not.
    let shuffled = ok(
        &mut core,
        "start_session",
        json!({"bookId":book,"mode":"shuffled","nowMs":now,"timezoneOffsetMinutes":0,"seed":7}),
    );
    let shuffled_rows = window(&mut core, &shuffled);
    assert_eq!(shuffled_rows.as_array().unwrap().len(), 1);
    assert_eq!(shuffled_rows[0]["word"]["wordKey"], before["wordKey"]);
    let task = shuffled_rows[0]["taskId"].clone();
    let wrong = ok(
        &mut core,
        "answer",
        json!({"sessionId":shuffled["id"],"taskId":task,"ok":false,"atMs":now}),
    );
    assert_eq!(
        wrong["remaining"], 1,
        "wrong shuffled answer queues its own retry"
    );
    let corrected = ok(
        &mut core,
        "correct_answer",
        json!({"sessionId":shuffled["id"],"answerId":task,"ok":true}),
    );
    assert_eq!(corrected["remaining"], 0);
    ok(
        &mut core,
        "end_session",
        json!({"sessionId":shuffled["id"]}),
    );
    let after = rows(&mut core, &book)[0].clone();
    assert_eq!(after["card"], before["card"]);
    assert_eq!(after["history"], before["history"]);
    let plan = ok(
        &mut core,
        "plan_study",
        json!({"bookId":book,"nowMs":now,"timezoneOffsetMinutes":0}),
    );
    assert_eq!(plan["graduated"], 1);
    assert_eq!(plan["shuffledNew"], 0);
    assert_eq!(plan["shuffledPractice"], 0);
    assert_eq!(plan["due"], 0);

    // Both tracks must survive a restart (the shuffled columns are persisted
    // separately from the ordered card/history).
    drop(core);
    let mut core = Core::open(&user, &lexicon).unwrap();
    let reopened_row = rows(&mut core, &book)[0].clone();
    assert_eq!(reopened_row["card"], before["card"]);
    assert_eq!(reopened_row["history"], before["history"]);

    // The shuffled FSRS card becomes due on its own timeline later. Answering
    // it again must still leave the ordered card and history untouched.
    let later = now + 8 * 86_400_000;
    let plan_later = ok(
        &mut core,
        "plan_study",
        json!({"bookId":book,"nowMs":later,"timezoneOffsetMinutes":0}),
    );
    assert_eq!(plan_later["graduated"], 1);
    assert_eq!(plan_later["shuffledNew"], 0);
    assert_eq!(plan_later["shuffledDue"], 1);
    let shuffled_later = ok(
        &mut core,
        "start_session",
        json!({"bookId":book,"mode":"shuffled","nowMs":later,"timezoneOffsetMinutes":0,"seed":7}),
    );
    let later_rows = window(&mut core, &shuffled_later);
    assert_eq!(later_rows.as_array().unwrap().len(), 1);
    ok(
        &mut core,
        "answer",
        json!({"sessionId":shuffled_later["id"],"taskId":later_rows[0]["taskId"],"ok":true,"atMs":later}),
    );
    ok(
        &mut core,
        "end_session",
        json!({"sessionId":shuffled_later["id"]}),
    );
    let final_row = rows(&mut core, &book)[0].clone();
    assert_eq!(final_row["card"], before["card"]);
    assert_eq!(final_row["history"], before["history"]);
    let plan_after = ok(
        &mut core,
        "plan_study",
        json!({"bookId":book,"nowMs":later,"timezoneOffsetMinutes":0}),
    );
    assert_eq!(plan_after["graduated"], 1);
    assert_eq!(plan_after["shuffledDue"], 0);
    assert_eq!(plan_after["shuffledPractice"], 0);
    assert_eq!(plan_after["shuffledNew"], 0);
}
