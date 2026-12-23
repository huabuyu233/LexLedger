use lexledger_core::service::Core;
use serde_json::{json, Value};
use std::{
    fs,
    io::{BufRead, BufReader, Read},
    process::{Child, Command, Stdio},
};

fn call(c: &mut Core, m: &str, p: Value) -> Value {
    serde_json::from_str(&c.call_json(&json!({"apiVersion":1,"method":m,"params":p}).to_string()))
        .unwrap()
}
fn ok(c: &mut Core, m: &str, p: Value) -> Value {
    let result = call(c, m, p);
    assert_eq!(result["ok"], true, "{m}: {result}");
    result["result"].clone()
}
struct Servers(Child);
impl Drop for Servers {
    fn drop(&mut self) {
        drop(self.0.stdin.take());
        let _ = self.0.wait();
    }
}

#[test]
fn rejects_wrong_profile_http_and_bad_keys_before_contact() {
    let dir = tempfile::tempdir().unwrap();
    let mut core = Core::open(&dir.path().join("test.db"), &dir.path().join("base.db")).unwrap();
    let profile = ok(&mut core, "list_profiles", json!({}))["active"].clone();
    let mut req = json!({"profileId":uuid::Uuid::new_v4(),"target":{"type":"webdav","url":"http://127.0.0.1:1/","username":"test","password":"sensitive"}});
    assert_eq!(
        call(&mut core, "sync_now", req.clone())["error"]["code"],
        "profile_mismatch"
    );
    req["profileId"] = profile;
    assert_eq!(
        call(&mut core, "sync_now", req.clone())["error"]["code"],
        "http_consent_required"
    );
    req["target"]["unexpected"] = json!("sensitive");
    let result = call(&mut core, "sync_now", req);
    assert_eq!(result["error"]["code"], "invalid_request");
    assert!(!result.to_string().contains("sensitive"));
}

#[test]
#[ignore = "requires LEXLEDGER_TEST_PYTHON with asyncssh, bcrypt and wsgidav"]
fn loopback_webdav_and_sftp() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path();
    for sub in ["dav", "ssh"] {
        fs::create_dir(root.join(sub)).unwrap();
    }
    let mut servers = Servers(
        Command::new(std::env::var_os("LEXLEDGER_TEST_PYTHON").unwrap())
            .args(["-u", "tests/fixtures/sync_servers.py"])
            .arg(root)
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .spawn()
            .unwrap(),
    );
    let mut line = String::new();
    BufReader::new(servers.0.stdout.take().unwrap())
        .read_line(&mut line)
        .unwrap();
    let info: Value = serde_json::from_str(&line).unwrap();
    let dav = json!({"type":"webdav","url":format!("http://127.0.0.1:{}/",info["web"]),"allowHttp":true,"username":"test","password":info["password"]});
    let ssh = json!({"type":"sftp","host":"127.0.0.1","port":info["ssh"],"username":"test","hostKeySha256":info["pin"],"directory":"/","password":info["password"]});
    for (sub, target) in [("dav", dav), ("ssh", ssh)] {
        let mut a = Core::open(&root.join(format!("{sub}-a.db")), &root.join("base.db")).unwrap();
        let mut b = Core::open(&root.join(format!("{sub}-b.db")), &root.join("base.db")).unwrap();
        let id = ok(&mut a, "list_profiles", json!({}))["active"].clone();
        ok(
            &mut b,
            "create_profile",
            json!({"name":"new device","profileId":id}),
        );
        ok(&mut b, "select_profile", json!({"profileId":id}));
        let mut sync = json!({"profileId":id,"target":target});
        let book = ok(
            &mut a,
            "import_book",
            json!({"name":"demo","entries":[{"word":"apple","note":"first"},{"word":"water"}]}),
        )["bookId"]
            .clone();
        let query = json!({"bookId":book});
        let sid = ok(
            &mut a,
            "start_session",
            json!({"bookId":book,"nowMs":1700000000000_i64,"timezoneOffsetMinutes":0}),
        );
        assert_eq!(
            call(&mut a, "sync_now", sync.clone())["error"]["code"],
            "study_active"
        );
        ok(
            &mut a,
            "answer",
            json!({"sessionId":sid["id"],"taskId":sid["currentTaskId"],"ok":true,"atMs":1700000000000_i64}),
        );
        ok(&mut a, "end_session", json!({"sessionId":sid["id"]}));
        for action in ["resume", "next"] {
            ok(
                &mut a,
                "quick_browse",
                json!({"bookId":book,"action":action}),
            );
        }
        let first = ok(&mut a, "sync_now", sync.clone());
        assert_eq!(first["sent"], 4);
        assert_eq!(ok(&mut a, "sync_now", sync.clone())["uploadedBytes"], 0);
        if sub == "dav" {
            let mut offline = sync.clone();
            offline["target"]["url"] = json!("http://127.0.0.1:0/");
            assert_eq!(
                call(&mut a, "sync_now", offline)["error"]["code"],
                "sync_network"
            );
            assert_eq!(ok(&mut a, "sync_now", sync.clone())["sent"], 0);
        }
        if sub == "ssh" {
            let mut bad = sync.clone();
            bad["target"]["hostKeySha256"] = json!(format!("SHA256:{}", "A".repeat(43)));
            assert_eq!(
                call(&mut b, "sync_now", bad)["error"]["code"],
                "ssh_connect"
            );
            sync["target"].as_object_mut().unwrap().remove("password");
            sync["target"]["privateKey"] = info["plain"].clone();
        }
        assert_eq!(ok(&mut b, "sync_now", sync.clone())["received"], 4);
        assert_eq!(
            ok(
                &mut b,
                "quick_browse",
                json!({"bookId":book,"action":"resume"})
            )["current"]["word"],
            "water"
        );
        let apple = ok(&mut b, "query_words", query.clone())["rows"][0].clone();
        assert_eq!(apple["note"], "first");
        assert_eq!(apple["history"][0]["ok"], true);
        if sub == "ssh" {
            sync["target"]["privateKey"] = info["encrypted"].clone();
            sync["target"]["passphrase"] = info["password"].clone();
        }
        let note = |text: &str| json!({"wordKey":"apple","field":"note","value":text});
        ok(&mut b, "set_personal", note("second"));
        ok(
            &mut a,
            "set_star",
            json!({"bookId":book,"wordId":apple["wordId"],"starred":true}),
        );
        let change = ok(&mut b, "sync_now", sync.clone());
        assert_eq!(change["sent"], 1);
        assert!(change["uploadedBytes"].as_u64() < first["uploadedBytes"].as_u64());
        assert_eq!(ok(&mut a, "sync_now", sync.clone())["received"], 1);
        assert_eq!(ok(&mut b, "sync_now", sync.clone())["sent"], 0);
        let apple = ok(&mut a, "query_words", query.clone())["rows"][0].clone();
        assert_eq!(apple["note"], "second");
        assert_eq!(apple["star"], true);
        eprintln!(
            "{sub}: initial {} bytes, note {} bytes",
            first["uploadedBytes"], change["uploadedBytes"]
        );
        for entry in fs::read_dir(root.join(sub)).unwrap() {
            let path = entry.unwrap().path();
            if path.extension().unwrap() == "gz" {
                let mut raw = String::new();
                flate2::read::GzDecoder::new(fs::File::open(path).unwrap())
                    .read_to_string(&mut raw)
                    .unwrap();
                for excluded in [
                    "shortcuts",
                    "base_lexicon",
                    "密码",
                    info["password"].as_str().unwrap(),
                    "PRIVATE KEY",
                ] {
                    assert!(!raw.contains(excluded));
                }
            }
        }
        ok(&mut a, "set_personal", note("local"));
        ok(&mut b, "set_personal", note("remote"));
        let send = ok(&mut b, "sync_now", sync.clone());
        assert_eq!(
            call(&mut a, "sync_now", sync.clone())["error"]["code"],
            "sync_conflict"
        );
        assert_eq!(
            ok(&mut a, "query_words", query.clone())["rows"][0]["note"],
            "local"
        );
        let marker = root.join(sub).join(format!(
            "lexledger-{}-{:016}.json",
            id.as_str().unwrap(),
            send["sequence"].as_u64().unwrap()
        ));
        fs::write(marker, b"INVALID").unwrap();
        assert_eq!(
            call(&mut a, "sync_now", sync)["error"]["code"],
            "sync_invalid"
        );
        assert_eq!(ok(&mut a, "query_words", query)["rows"][0]["note"], "local");
    }
}
