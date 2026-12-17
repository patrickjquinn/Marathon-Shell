//! systemd-resolved's lookup hook (`io.systemd.Resolve.Hook`, systemd 259):
//! resolved asks before it resolves a listed name, so every resolver on the
//! phone, Android's included, gets the answer. The list is resolved's filter,
//! so other names never reach here. A blocked name is NXDOMAIN; anything
//! else, or no answer at all, lets resolved go on as usual.

use std::io::{self, BufRead, BufReader, Write};
use std::os::unix::fs::PermissionsExt;
use std::os::unix::net::{UnixListener, UnixStream};
use std::path::Path;
use std::sync::{Arc, PoisonError};
use std::{fs, thread};

use serde_json::{json, Value};

use crate::{Rules, Shared};

const NXDOMAIN: i64 = 3;

pub fn listen(path: &Path, shared: &Arc<Shared>) -> io::Result<()> {
    if let Some(dir) = path.parent() {
        fs::create_dir_all(dir)?;
    }
    fs::remove_file(path).ok();
    let listener = UnixListener::bind(path)?;
    // resolved connects as its own user.
    fs::set_permissions(path, fs::Permissions::from_mode(0o666))?;
    let shared = Arc::clone(shared);
    thread::spawn(move || {
        for stream in listener.incoming().flatten() {
            let shared = Arc::clone(&shared);
            thread::spawn(move || serve(stream, &shared));
        }
    });
    Ok(())
}

fn serve(stream: UnixStream, shared: &Shared) {
    let Ok(mut out) = stream.try_clone() else {
        return;
    };
    let mut input = BufReader::new(stream);
    let mut message = Vec::new();
    while matches!(input.read_until(0, &mut message), Ok(n) if n > 0) {
        message.pop();
        let call: Value = serde_json::from_slice(&message).unwrap_or_default();
        message.clear();
        let reply = match call["method"].as_str().unwrap_or_default() {
            "io.systemd.Resolve.Hook.QueryFilter" => {
                let Ok(filter) = out.try_clone() else {
                    return;
                };
                // Under the lock, so no announce falls between the reply and
                // the registration.
                let mut filters = shared
                    .filters
                    .lock()
                    .unwrap_or_else(PoisonError::into_inner);
                if out.write_all(&filter_reply(&shared.rules())).is_err() {
                    return;
                }
                filters.push(filter);
                continue;
            }
            "io.systemd.Resolve.Hook.ResolveRecord" => {
                let names = call["parameters"]["question"]
                    .as_array()
                    .into_iter()
                    .flatten()
                    .filter_map(|q| q["key"]["name"].as_str());
                if shared.blocks(names) {
                    json!({ "parameters": { "rcode": NXDOMAIN } })
                } else {
                    json!({ "parameters": {} })
                }
            }
            method => json!({
                "error": "org.varlink.service.MethodNotFound",
                "parameters": { "method": method },
            }),
        };
        if call["oneway"].as_bool() != Some(true) && send(&mut out, &reply).is_err() {
            return;
        }
    }
}

/// The list as resolved's filter; empty while off, so it never asks. List
/// lines are validated domains, which need no JSON escaping.
fn filter_reply(rules: &Rules) -> Vec<u8> {
    let text = if rules.on { rules.list.text() } else { "" };
    let mut reply = Vec::with_capacity(text.len() * 11 / 10 + 64);
    reply.extend_from_slice(br#"{"parameters":{"filterDomains":["#);
    for (i, domain) in text.lines().enumerate() {
        if i > 0 {
            reply.push(b',');
        }
        reply.push(b'"');
        reply.extend_from_slice(domain.as_bytes());
        reply.push(b'"');
    }
    reply.extend_from_slice(br#"]},"continues":true}"#);
    reply.push(0);
    reply
}

fn send(out: &mut UnixStream, reply: &Value) -> io::Result<()> {
    let mut bytes = serde_json::to_vec(reply)?;
    bytes.push(0);
    out.write_all(&bytes)
}

/// Sends resolved's open filter queries the current list.
pub fn announce(shared: &Shared) {
    let mut filters = shared
        .filters
        .lock()
        .unwrap_or_else(PoisonError::into_inner);
    let reply = filter_reply(&shared.rules());
    filters.retain_mut(|f| f.write_all(&reply).is_ok());
}

#[cfg(test)]
#[allow(clippy::unwrap_used, reason = "tests")]
mod tests {
    use super::*;
    use crate::list::{Blocklist, MIN_DOMAINS};
    use crate::Rules;
    use std::io::Read;

    fn call(stream: &mut UnixStream, message: &Value) -> Value {
        send(stream, message).unwrap();
        let mut reply = Vec::new();
        let mut byte = [0];
        while stream.read(&mut byte).unwrap() == 1 && byte[0] != 0 {
            reply.push(byte[0]);
        }
        serde_json::from_slice(&reply).unwrap()
    }

    fn resolve(name: &str) -> Value {
        json!({
            "method": "io.systemd.Resolve.Hook.ResolveRecord",
            "parameters": { "question": [
                { "key": { "class": 1, "type": 1, "name": name } },
                { "key": { "class": 1, "type": 28, "name": name } },
            ] },
        })
    }

    #[test]
    fn resolved_gets_nxdomain_for_blocked_names_only() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("hook.d/marathon");
        let mut source: Vec<String> = (0..MIN_DOMAINS).map(|i| format!("f{i}.example")).collect();
        source.push("ads.example.com".into());
        source.push("tracker.net".into());
        let shared = Arc::new(Shared::default());
        shared.set_rules(Rules {
            on: true,
            list: Arc::new(Blocklist::parse(&source.join("\n")).unwrap()),
            allowed: vec!["ok.tracker.net".into()],
        });
        listen(&path, &shared).unwrap();

        let mut filter = UnixStream::connect(&path).unwrap();
        let first = call(
            &mut filter,
            &json!({ "method": "io.systemd.Resolve.Hook.QueryFilter", "more": true }),
        );
        assert_eq!(first["continues"], true);
        let domains = first["parameters"]["filterDomains"].as_array().unwrap();
        assert_eq!(domains.len(), MIN_DOMAINS + 2);
        assert!(domains.contains(&json!("ads.example.com")));

        let mut c = UnixStream::connect(&path).unwrap();
        assert_eq!(
            call(&mut c, &resolve("x.ads.example.com"))["parameters"]["rcode"],
            3
        );
        assert_eq!(
            call(&mut c, &resolve("ADS.example.com."))["parameters"]["rcode"],
            3
        );
        assert_eq!(
            call(&mut c, &resolve("example.com")),
            json!({ "parameters": {} })
        );
        assert_eq!(
            call(&mut c, &resolve("ok.tracker.net")),
            json!({ "parameters": {} })
        );
        assert_eq!(
            call(&mut c, &resolve("a.ok.tracker.net")),
            json!({ "parameters": {} })
        );
        assert_eq!(
            call(&mut c, &resolve("tracker.net"))["parameters"]["rcode"],
            3
        );
        assert_eq!(
            shared.recent(),
            ["tracker.net", "ads.example.com", "x.ads.example.com"]
        );
        assert_eq!(
            call(&mut c, &json!({ "method": "org.example.Nope" }))["error"],
            "org.varlink.service.MethodNotFound"
        );

        shared.set_rules(Rules::default());
        announce(&shared);
        let mut reply = Vec::new();
        let mut byte = [0];
        while filter.read(&mut byte).unwrap() == 1 && byte[0] != 0 {
            reply.push(byte[0]);
        }
        let off: Value = serde_json::from_slice(&reply).unwrap();
        assert_eq!(off["parameters"]["filterDomains"], json!([]));
        assert_eq!(
            call(&mut c, &resolve("x.ads.example.com")),
            json!({ "parameters": {} })
        );
    }
}
