use lexledger_core::service::Core;
use serde_json::{json, Value};
fn call(core: &mut Core, method: &str, params: Value) -> Value {
    serde_json::from_str(
        &core.call_json(&json!({"apiVersion":1,"method":method,"params":params}).to_string()),
    )
    .unwrap()
}
fn ok(core: &mut Core, method: &str, params: Value) -> Value {
    let reply = call(core, method, params);
    assert_eq!(reply["ok"], true, "{method}: {reply}");
    reply["result"].clone()
}

#[test]
fn canonical_wordbooks_roundtrip_without_personal_data() {
    let dir = tempfile::tempdir().unwrap();
    let mut core = Core::open(&dir.path().join("user.db"), &dir.path().join("base.db")).unwrap();
    let draft = ok(
        &mut core,
        "prepare_text",
        json!({"text":"word\tmeaning\tunit\tnote\tus\tuk\nbank\t银行\tA\tprivate\tus1\tuk1\nbank\t岸\tB\nriver\t河\tC"}),
    );
    assert_eq!(draft["merged"], 1);
    let params = json!({"draftId":draft["draftId"],"name":"Test"});
    let book = ok(&mut core, "commit_import", params.clone())["bookId"].clone();
    assert_eq!(
        call(&mut core, "commit_import", params)["error"]["code"],
        "stale_import"
    );
    ok(
        &mut core,
        "set_personal",
        json!({"wordKey":"bank","field":"definition","value":"personal definition"}),
    );
    let doc = ok(&mut core, "export_book", json!({"bookId":book}));
    assert_eq!(doc["format"], "lexledger.book");
    assert_eq!(doc["version"], 1);
    let first = &doc["words"][0];
    assert_eq!(first["meaning"], "银行、岸");
    assert_eq!(first["unit"], "A");
    assert_eq!(first["us"], "us1");
    assert_eq!(first["uk"], "uk1");
    for hidden in [
        "private",
        "personal definition",
        "note",
        "anki",
        "star",
        "card",
    ] {
        assert!(!doc.to_string().contains(hidden));
    }
    let file = json!({"name":"test.lexledger.json","content":serde_json::to_vec(&doc).unwrap()});
    let draft = ok(&mut core, "prepare_file", file);
    assert_eq!(draft["name"], "Test");
    assert_eq!(draft["total"], 2);
    let next = ok(
        &mut core,
        "commit_import",
        json!({"draftId":draft["draftId"],"name":"Test"}),
    );
    assert_ne!(next["bookId"], book);
    let second = ok(&mut core, "export_book", json!({"bookId":next["bookId"]}));
    assert_eq!(second["words"][0]["meaning"], first["meaning"]);
    assert_ne!(second["words"][0]["id"], first["id"]);
    let mut future = doc;
    future["version"] = json!(2);
    assert_eq!(
        call(
            &mut core,
            "prepare_text",
            json!({"text":future.to_string()})
        )["error"]["code"],
        "import_error"
    );
}
