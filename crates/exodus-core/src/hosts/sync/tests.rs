use serde_json::{Value, json};

use super::*;

fn hosts(v: Value) -> Vec<Host> {
    serde_json::from_value(v).expect("hosts")
}

fn sample() -> Vec<Host> {
    hosts(json!([
        {"id": "a", "name": "Casa", "icon": "server", "address": "unix:///x", "future": {"k": [1, 2]}},
        {"id": "b", "name": "Notebook", "source": "init.lua", "address": "tcp://b"}
    ]))
}

#[test]
fn unknown_fields_survive_a_round_trip() {
    let list = sample();
    let back: Value = serde_json::to_value(&list).expect("ser");
    assert_eq!(back[0]["future"], json!({"k": [1, 2]}));
    assert_eq!(back[0]["address"], "unix:///x");
    assert!(back[1].get("icon").is_none());
}

#[test]
fn rename_keeps_every_field() {
    let mut sync = HostSync::default();
    sync.apply_remote(sample());
    let HostOp::Put(host) = sync.rename("a", "Servidor").expect("op") else {
        panic!("expected put");
    };
    assert_eq!(host.name, "Servidor");
    assert_eq!(host.extra["future"], json!({"k": [1, 2]}));
    assert_eq!(host.icon.as_deref(), Some("server"));
}

#[test]
fn apply_remote_reports_the_diff() {
    let mut sync = HostSync::from_cache(HostCache {
        home: None,
        hosts: sample(),
    });
    let remote = hosts(json!([
        {"id": "a", "name": "Casa 2", "icon": "server", "address": "unix:///x", "future": {"k": [1, 2]}},
        {"id": "c", "name": "Novo"}
    ]));
    let d = sync.apply_remote(remote);
    assert_eq!(d.added[0].id, "c");
    assert_eq!(d.removed[0].id, "b");
    assert_eq!(d.changed[0].name, "Casa 2");
    assert!(sync.apply_remote(sync.hosts().to_vec()).is_empty());
}

#[test]
fn hosts_changed_payload_shapes() {
    let mut sync = HostSync::default();
    let a = sync
        .apply_changed(&json!({"hosts": [{"id": "x"}]}))
        .expect("obj");
    assert_eq!(a.added.len(), 1);
    let b = sync
        .apply_changed(&json!([{"id": "x"}, {"id": "y"}]))
        .expect("arr");
    assert_eq!(b.added.len(), 1);
    assert!(sync.apply_changed(&json!("nope")).is_err());
}

#[test]
fn plan_turns_local_edits_into_ops() {
    let mut sync = HostSync::default();
    sync.apply_remote(hosts(json!([
        {"id": "a", "name": "A", "x": 1},
        {"id": "b", "name": "B"}
    ])));
    let mut desired = sync.hosts().to_vec();
    desired[0].name = "A2".into();
    desired.remove(1);
    desired.push(hosts(json!([{"id": "n", "name": "N"}])).remove(0));
    let ops = sync.plan(&desired).expect("plan");
    assert_eq!(ops.len(), 3);
    assert!(matches!(&ops[0], HostOp::Put(h) if h.id == "n"));
    assert!(matches!(&ops[1], HostOp::Put(h) if h.id == "a" && h.extra["x"] == 1));
    assert_eq!(ops[2], HostOp::Remove("b".into()));
    assert!(sync.plan(sync.hosts()).expect("noop").is_empty());
    assert_eq!(sync.hosts().len(), 2, "cache only changes via the server");
}

#[test]
fn read_only_hosts_reject_edits() {
    let mut sync = HostSync::default();
    sync.apply_remote(sample());
    assert!(matches!(sync.remove("b"), Err(HostError::ReadOnly(_))));
    assert!(matches!(sync.rename("b", "x"), Err(HostError::ReadOnly(_))));
    assert!(matches!(sync.remove("zzz"), Err(HostError::Unknown(_))));
    assert!(matches!(sync.plan(&[]), Err(HostError::ReadOnly(_))));
    assert_eq!(sync.remove("a").expect("ok"), HostOp::Remove("a".into()));
}

#[test]
fn cache_serializes_compactly() {
    let cache = HostCache {
        home: Some("tcp://casa".into()),
        hosts: sample(),
    };
    let text = serde_json::to_string(&cache).expect("ser");
    let back: HostCache = serde_json::from_str(&text).expect("de");
    assert_eq!(back, cache);
    let empty: HostCache = serde_json::from_str("{}").expect("de");
    assert_eq!(empty, HostCache::default());
}
