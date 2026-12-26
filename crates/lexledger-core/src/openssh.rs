//! Discover names only. OpenSSH resolves the selected Host, identity, agent and jump hosts.
use super::{error, ApiError, Result};
use russh_sftp::client::SftpSession;
use std::{
    collections::{BTreeMap, HashSet},
    env, fs,
    path::{Path, PathBuf},
    process::Stdio,
};
use tokio::process::{Child, Command};

pub(super) fn hosts() -> Vec<String> {
    env::var_os("USERPROFILE")
        .map(|home| discover(&PathBuf::from(home).join(".ssh")))
        .unwrap_or_default()
}

fn valid_name(name: &str) -> bool {
    !name.is_empty()
        && name.len() <= 255
        && !name.starts_with('-')
        && name
            .chars()
            .all(|c| c.is_alphanumeric() || "._-:".contains(c))
}

fn discover(root: &Path) -> Vec<String> {
    let Ok(root) = root.canonicalize() else {
        return Vec::new();
    };
    let mut names = BTreeMap::new();
    let mut seen = HashSet::new();
    let mut pending = vec![root.join("config")];
    // User Include paths are relative to ~/.ssh. Confine discovery there, bound
    // recursion, and never evaluate Match exec or run commands while listing.
    while let Some(path) = pending.pop() {
        let Ok(path) = path.canonicalize() else {
            continue;
        };
        if !path.starts_with(&root) || !seen.insert(path.clone()) {
            continue;
        }
        if seen.len() > 128 {
            break;
        }
        if !path
            .metadata()
            .is_ok_and(|m| m.is_file() && m.len() <= 1024 * 1024)
        {
            continue;
        }
        let Ok(config) = fs::read_to_string(path) else {
            continue;
        };
        for line in config.trim_start_matches('\u{feff}').lines() {
            let line = line.split('#').next().unwrap_or("").trim();
            let Some((key, args)) = line.split_once([' ', '\t', '=']) else {
                continue;
            };
            let args = args.trim().trim_start_matches('=').trim();
            if key.eq_ignore_ascii_case("Host") {
                for name in args.split_whitespace().map(|s| s.trim_matches('"')) {
                    if valid_name(name) {
                        names
                            .entry(name.to_lowercase())
                            .or_insert_with(|| name.to_owned());
                    }
                }
            } else if key.eq_ignore_ascii_case("Include") {
                let mut quoted = false;
                for item in args
                    .split(|c: char| {
                        if c == '"' {
                            quoted = !quoted;
                        }
                        !quoted && c.is_whitespace()
                    })
                    .filter(|s| !s.is_empty())
                {
                    let item = item.trim_matches('"').replace('\\', "/");
                    let spec = root.join(item.strip_prefix("~/.ssh/").unwrap_or(&item));
                    let Some(parent) = spec.parent() else {
                        continue;
                    };
                    let Some(file) = spec.file_name().and_then(|p| p.to_str()) else {
                        continue;
                    };
                    let Ok(pattern) = glob::Pattern::new(file) else {
                        continue;
                    };
                    if !parent.starts_with(&root)
                        || parent
                            .components()
                            .any(|p| p == std::path::Component::ParentDir)
                    {
                        continue;
                    }
                    let Ok(folder) = parent.canonicalize() else {
                        continue;
                    };
                    if !folder.starts_with(&root) {
                        continue;
                    }
                    if let Ok(entries) = fs::read_dir(folder) {
                        pending.extend(
                            entries
                                .flatten()
                                .filter(|e| pattern.matches(&e.file_name().to_string_lossy()))
                                .take(128usize.saturating_sub(pending.len()))
                                .map(|e| e.path()),
                        );
                    }
                }
            }
        }
    }
    names.into_values().collect()
}

fn failed() -> ApiError {
    error(
        "ssh_config",
        "本机 SSH 连接失败，请检查 OpenSSH、主机信任和免密登录",
    )
}

pub(super) async fn connect(alias: &str) -> Result<(Child, SftpSession)> {
    if !valid_name(alias) || !hosts().iter().any(|name| name == alias) {
        return Err(error("ssh_config", "本机 SSH 配置已变更，请重新选择"));
    }
    let ssh = PathBuf::from(env::var_os("SystemRoot").ok_or_else(failed)?)
        .join("System32/OpenSSH/ssh.exe");
    let mut child = Command::new(ssh)
        .args([
            "-T",
            "-oBatchMode=yes",
            "-oStrictHostKeyChecking=yes",
            "-oUpdateHostKeys=no",
            "-oClearAllForwardings=yes",
            "-oPermitLocalCommand=no",
            "-oForwardAgent=no",
            "-oConnectTimeout=8",
            "-s",
            alias,
            "sftp",
        ])
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .creation_flags(0x08000000) // CREATE_NO_WINDOW
        .kill_on_drop(true)
        .spawn()
        .map_err(|_| failed())?;
    let stream = tokio::io::join(
        child.stdout.take().ok_or_else(failed)?,
        child.stdin.take().ok_or_else(failed)?,
    );
    let files = SftpSession::new(stream).await.map_err(|_| failed())?;
    Ok((child, files))
}

#[test]
fn finds_concrete_aliases_in_local_config_and_includes_only() {
    let home = tempfile::tempdir().unwrap();
    let root = home.path().join(".ssh");
    fs::create_dir_all(root.join("config d")).unwrap();
    fs::write(home.path().join("other"), "Host outside").unwrap();
    fs::write(
        root.join("config"),
        concat!(
        "\u{feff}Host Alpha example.net # comment\nHost * !excluded -option bad? *.ext bad;name\n",
        "host=alpha\n Include \"config d/*.conf\" ../other\nHostName ignored\n",
    ),
    )
    .unwrap();
    fs::write(
        root.join("config d/local.conf"),
        "HOST = work-1\nInclude config\n",
    )
    .unwrap();
    fs::write(root.join("config d/unrelated"), "Host unused").unwrap();
    assert_eq!(discover(&root), ["Alpha", "example.net", "work-1"]);
}
