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
        let isolated = tempfile::tempdir().unwrap();
        let names = file_services(isolated.path(), &target, &target, "/", "/");
        for (i, file) in names.as_array().unwrap().iter().enumerate() {
            let path = root.join(sub).join("备份").join(file.as_str().unwrap());
            if i == 0 {
                assert!(!path.exists())
            } else {
                verify_backup(isolated.path(), &fs::read(path).unwrap(), i)
            }
        }
        let mut app = Core::open(
            &isolated.path().join("default.db"),
            &isolated.path().join("base.db"),
        )
        .unwrap();
        ok(
            &mut app,
            "sync_check",
            json!({"target":target,"directory":""}),
        );
        ok(
            &mut app,
            "cloud_backup",
            json!({"target":target,"intervalHours":6,"keep":7}),
        );
        for dir in ["同步", "备份"] {
            assert!(root.join(sub).join("单词簿").join(dir).is_dir())
        }
        let shared = root.join(sub).join("shared");
        fs::create_dir(&shared).unwrap();
        let mut connection = target.clone();
        if sub == "dav" {
            connection["url"] = json!(format!("{}shared/", target["url"].as_str().unwrap()));
        } else {
            connection["directory"] = json!("/shared");
        }
        review_device_sync(root, &shared, sub, connection);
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
            if path.extension().is_some_and(|ext| ext == "gz") {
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
        // B only knows the original apple review. Resetting that snapshot
        // must not erase A's unsynced work on a different word.
        let session = ok(
            &mut a,
            "start_session",
            json!({"bookId":book,"nowMs":1700000001000_i64,"timezoneOffsetMinutes":0}),
        );
        ok(
            &mut a,
            "answer",
            json!({"sessionId":session["id"],"taskId":session["currentTaskId"],"ok":true,"atMs":1700000001000_i64}),
        );
        ok(&mut a, "end_session", json!({"sessionId":session["id"]}));
        ok(&mut b, "reset_book", query.clone());
        ok(&mut b, "sync_now", sync.clone());
        ok(&mut a, "sync_now", sync.clone());
        ok(&mut b, "sync_now", sync.clone());
        for core in [&mut a, &mut b] {
            let rows = ok(core, "query_words", query.clone())["rows"].clone();
            assert_eq!(rows[0]["history"], json!([]));
            assert_eq!(rows[0]["star"], false);
            assert_eq!(rows[1]["history"][0]["ok"], true);
            assert_eq!(
                ok(
                    core,
                    "quick_browse",
                    json!({"bookId":book,"action":"resume"})
                )["index"],
                0
            );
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

fn review_device_sync(root: &std::path::Path, folder: &std::path::Path, sub: &str, target: Value) {
    let open = |name: &str| {
        Core::open(
            &root.join(format!("{sub}-{name}.db")),
            &root.join("base.db"),
        )
        .unwrap()
    };
    let mut local = open("desktop");
    let mut other = open("phone");
    let check = |core: &mut Core| ok(core, "sync_check", json!({"target":target,"startup":true}));
    let background = |core: &mut Core| {
        ok(
            core,
            "sync_check",
            json!({"target":target,"background":true}),
        )
    };
    let decide = |core: &mut Core, prompt: &Value, choice: &str| {
        ok(
            core,
            "sync_check",
            json!({"target":target,"decision":{"token":prompt["token"],"choice":choice}}),
        )
    };
    let book = ok(
        &mut local,
        "import_book",
        json!({"name":"demo","entries":[{"word":"apple"},{"word":"water"}]}),
    )["bookId"]
        .clone();
    let change = |core: &mut Core, value: &str| {
        ok(
            core,
            "set_personal",
            json!({"wordKey":"apple","field":"note","value":value}),
        );
    };
    let note = |core: &mut Core| {
        ok(core, "query_words", json!({"bookId":book}))["rows"][0]["note"].clone()
    };
    let prompt = check(&mut local);
    assert_eq!(prompt["status"], "confirm");
    assert_eq!(prompt["emptyCloud"], true);
    assert_eq!(fs::read_dir(folder).unwrap().count(), 0);
    change(&mut local, "first");
    let updated = decide(&mut local, &prompt, "local");
    assert_eq!(updated["status"], "confirm", "stale local confirmation");
    assert_eq!(fs::read_dir(folder).unwrap().count(), 0);
    assert_eq!(decide(&mut local, &updated, "local")["sent"], 2);
    assert_eq!(check(&mut other)["received"], 2);
    assert_eq!(note(&mut other), "first");
    change(&mut local, "silent");
    assert_eq!(background(&mut local)["sent"], 1);
    assert_eq!(background(&mut other)["received"], 1);
    assert_eq!(note(&mut other), "silent");
    drop(other);
    let mut other = open("phone");
    assert_eq!(check(&mut other)["status"], "equal");
    change(&mut local, "desktop");
    let pending = check(&mut local);
    assert!(pending["cloudModifiedMs"].is_number() && pending["localModifiedMs"].is_number());
    assert_eq!(note(&mut other), "silent");
    change(&mut other, "phone");
    let mobile = check(&mut other);
    assert_eq!(decide(&mut other, &mobile, "local")["sent"], 1);
    let conflict = decide(&mut local, &pending, "local");
    assert_eq!(
        conflict["status"], "conflict",
        "remote advanced after dialog"
    );
    assert_eq!(conflict["conflicts"], 1);
    assert_eq!(background(&mut local)["status"], "conflict");
    assert_eq!(note(&mut local), "desktop");
    assert_eq!(decide(&mut local, &conflict, "cloud")["sent"], 0);
    assert_eq!(note(&mut local), "phone");
    change(&mut other, "mobile");
    change(&mut local, "winner");
    let mobile = check(&mut other);
    decide(&mut other, &mobile, "local");
    let prompt = check(&mut local);
    assert_eq!(prompt["status"], "conflict");
    assert_eq!(decide(&mut local, &prompt, "local")["sent"], 1);
    assert_eq!(check(&mut other)["received"], 1);
    assert_eq!(note(&mut other), "winner");
    assert_eq!(check(&mut local)["status"], "equal");

    // Different devices answering the same word offline create two distinct
    // event IDs. Explicit cloud selection must replace only this word's log.
    for (core, answer) in [(&mut local, false), (&mut other, true)] {
        let session = ok(
            core,
            "start_session",
            json!({"bookId":book,"nowMs":1700000000000_i64,"timezoneOffsetMinutes":0}),
        );
        ok(
            core,
            "answer",
            json!({"sessionId":session["id"],"taskId":session["currentTaskId"],"ok":answer,"atMs":1700000000000_i64}),
        );
        ok(core, "end_session", json!({"sessionId":session["id"]}));
    }
    let mobile = check(&mut other);
    decide(&mut other, &mobile, "local");
    let prompt = check(&mut local);
    assert_eq!(prompt["conflicts"], 1);
    decide(&mut local, &prompt, "cloud");
    let query = json!({"bookId":book});
    let history = ok(&mut local, "query_words", query.clone())["rows"][0]["history"].clone();
    assert_eq!(history[0]["ok"], true);
    assert_eq!(history.as_array().unwrap().len(), 1);
    assert_eq!(check(&mut local)["status"], "equal");
    ok(&mut local, "delete_book", query.clone());
    assert_eq!(check(&mut local)["sent"], 0);
    assert_eq!(check(&mut other)["status"], "equal");
    assert_eq!(
        ok(&mut other, "query_words", query)["rows"][0]["history"],
        history
    );
}
// Use two independent clients, including a live upload while answering.
fn file_services(
    root: &std::path::Path,
    a_target: &Value,
    b_target: &Value,
    path_a: &str,
    path_b: &str,
) -> Value {
    let mut a = Core::open(&root.join("live-a.db"), &root.join("base.db")).unwrap();
    let mut b = Core::open(&root.join("live-b.db"), &root.join("base.db")).unwrap();
    let folder = "英语 & 进度";
    let dir = |target: &Value, path: &str| json!({"target":target,"path":path});
    let mut create = dir(a_target, path_a);
    create["create"] = json!(folder);
    let a_path = ok(&mut a, "remote_directory", create.clone())["path"].clone();
    assert_eq!(
        call(&mut a, "remote_directory", create)["error"]["code"],
        "folder_exists"
    );
    let listed = ok(&mut b, "remote_directory", dir(b_target, path_b));
    assert!(listed["folders"]
        .as_array()
        .unwrap()
        .contains(&json!(folder)));
    let b_path = format!("{}/{folder}", path_b.trim_end_matches('/'));
    let sync_a = json!({"target":a_target,"directory":a_path,"background":true});
    let sync_b = json!({"target":b_target,"directory":b_path,"background":true});
    let book = ok(
        &mut a,
        "import_book",
        json!({"name":"sync-test","entries":[{"word":"apple"},{"word":"water"}]}),
    )["bookId"]
        .clone();
    let prompt = ok(&mut a, "sync_check", sync_a.clone());
    assert_eq!(prompt["status"], "confirm");
    let mut consent = sync_a.clone();
    consent["decision"] = json!({"token":prompt["token"],"choice":"local"});
    assert_eq!(ok(&mut a, "sync_check", consent)["sent"], 1);
    assert_eq!(ok(&mut b, "sync_check", sync_b.clone())["received"], 1);
    let sid = ok(
        &mut a,
        "start_session",
        json!({"bookId":book,"nowMs":1700000000000_i64,"timezoneOffsetMinutes":0}),
    );
    ok(
        &mut a,
        "answer",
        json!({"sessionId":sid["id"],"taskId":sid["currentTaskId"],"ok":true,"atMs":1700000000000_i64}),
    );
    assert_eq!(ok(&mut a, "sync_check", sync_a.clone())["sent"], 1);
    assert_eq!(ok(&mut b, "sync_check", sync_b.clone())["received"], 1);
    ok(
        &mut b,
        "set_personal",
        json!({"wordKey":"apple","field":"note","value":"second"}),
    );
    assert_eq!(ok(&mut b, "sync_check", sync_b.clone())["sent"], 1);
    assert_eq!(
        ok(&mut a, "sync_check", sync_a.clone())["status"],
        "deferred"
    );
    ok(&mut a, "end_session", json!({"sessionId":sid["id"]}));
    assert_eq!(ok(&mut a, "sync_check", sync_a)["received"], 1);
    let mut backup = dir(b_target, path_b);
    backup["create"] = json!("备份");
    let backup_path = ok(&mut b, "remote_directory", backup)["path"].clone();
    let mut req = json!({"target":b_target,"directory":backup_path,"keep":1,"intervalHours":24});
    let first = ok(&mut b, "cloud_backup", req.clone());
    assert_eq!(first["status"], "uploaded");
    assert_eq!(ok(&mut b, "cloud_backup", req.clone())["status"], "waiting");
    req["force"] = json!(true);
    let second = ok(&mut b, "cloud_backup", req);
    assert_eq!(second["cleanupPending"], 0);
    let third = ok(
        &mut a,
        "cloud_backup",
        json!({"target":a_target,"directory":format!("{path_a}/备份"),"keep":1,"intervalHours":1}),
    );
    assert_eq!(third["status"], "uploaded");
    json!([first["name"], second["name"], third["name"]])
}

#[test]
#[cfg(windows)]
#[ignore = "uses an explicitly supplied shared WebDAV/SFTP test directory"]
fn live_shared_test_folder() {
    let env = |key| std::env::var(key).expect("missing live test setting");
    let url = env("LEXLEDGER_TEST_DAV_ROOT");
    let username = env("LEXLEDGER_TEST_DAV_USER");
    let password = env("LEXLEDGER_TEST_DAV_SECRET");
    let ssh_path = env("LEXLEDGER_TEST_SSH_DIR");
    let alias = env("LEXLEDGER_TEST_SSH_ALIAS");
    let dav = json!({"type":"webdav","url":url,"username":username,"password":password});
    let ssh = json!({"type":"openssh","alias":alias,"directory":"/"});
    let tmp = tempfile::tempdir().unwrap();
    let mut c = Core::open(&tmp.path().join("empty.db"), &tmp.path().join("base.db")).unwrap();
    let name = format!("lexledger-test-{}", uuid::Uuid::new_v4());
    let out = ok(
        &mut c,
        "remote_directory",
        json!({"target":dav,"path":"/","create":name}),
    );
    assert!(out["created"].as_bool().unwrap());
    eprintln!("created {name}");
    let rt = tokio::runtime::Builder::new_current_thread()
        .enable_all()
        .build()
        .unwrap();
    let client = reqwest::Client::builder()
        .redirect(reqwest::redirect::Policy::none())
        .timeout(std::time::Duration::from_secs(30))
        .build()
        .unwrap();
    let child = format!("{}/{name}/", url.trim_end_matches('/'));
    let run = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
        let names = file_services(tmp.path(), &dav, &ssh, &name, &format!("{ssh_path}/{name}"));
        rt.block_on(async {
            for (i, file) in names.as_array().unwrap().iter().enumerate() {
                let response = client
                    .get(format!("{child}备份/{}", file.as_str().unwrap()))
                    .basic_auth(&username, Some(&password))
                    .send()
                    .await
                    .unwrap();
                if i == 0 {
                    assert_eq!(response.status().as_u16(), 404)
                } else {
                    assert!(response.status().is_success());
                    verify_backup(tmp.path(), &response.bytes().await.unwrap(), i)
                }
            }
        })
    }));
    rt.block_on(async {
        let res = client
            .delete(&child)
            .basic_auth(&username, Some(&password))
            .send()
            .await
            .unwrap();
        assert!(res.status().is_success());
        assert_eq!(
            client
                .get(&child)
                .basic_auth(&username, Some(&password))
                .send()
                .await
                .unwrap()
                .status()
                .as_u16(),
            404
        );
    });
    eprintln!("cleaned {name}");
    if let Err(e) = run {
        std::panic::resume_unwind(e)
    }
}
fn verify_backup(root: &std::path::Path, data: &[u8], i: usize) {
    let mut bytes = Vec::new();
    flate2::read::GzDecoder::new(data)
        .read_to_end(&mut bytes)
        .unwrap();
    let db = root.join(format!("restore-{i}.db"));
    fs::write(&db, bytes).unwrap();
    let mut copy = Core::open_existing(&db, &root.join("base.db")).unwrap();
    let export = ok(&mut copy, "export_data", json!({}));
    assert_eq!(export["personal"]["apple"]["note"], "second");
    assert_eq!(export["books"].as_array().unwrap().len(), 1);
}
