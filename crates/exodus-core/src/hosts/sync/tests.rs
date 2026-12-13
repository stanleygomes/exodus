use serde_json::{Value, json};

use super::*;
use crate::hosts::HostDiagnostic;

const ATTIC: &str = "host:6f1c1d4e-2b7a-5c39-8e0f-3a9b7c5d1e2f";
const STUDIO: &str = "host:0199abcd-1234-7abc-8def-0123456789ab";
const HASH: &str = "9f2c4e1a0b3d5f7e9a1c3e5f7b9d1f3a5c7e9b1d3f5a7c9e1b3d5f7a9c1e3f5b";

fn fixture() -> HostList {
    serde_json::from_str(include_str!("list.json")).expect("fixture")
}

fn host(v: Value) -> Host {
    serde_json::from_value(v).expect("host")
}

fn synced() -> HostSync {
    let mut sync = HostSync::default();
    sync.apply_list(fixture());
    sync
}

#[test]
fn fixture_parses_every_documented_field() {
    let list = fixture();
    assert_eq!(list.hash, HASH);
    let [attic, studio] = &list.hosts[..] else {
        panic!("two hosts");
    };
    assert!(attic.is_declared());
    assert_eq!(attic.source.as_deref(), Some("init.lua:4"));
    assert_eq!(studio.label, "studio");
    assert_eq!(studio.endpoints.len(), 2);
    assert_eq!(studio.icon.as_deref(), Some("server"));
    assert_eq!(studio.added_from.as_deref(), Some("laptop"));
    assert!(studio.host_id.is_some() && studio.updated_at.is_some());
    assert_eq!(studio.extra.keys().collect::<Vec<_>>(), ["future"]);
    assert!(!list.diagnostics[0].is_error());
}

#[test]
fn nulls_and_missing_optionals_are_empty() {
    let list: HostList = serde_json::from_value(json!({"hosts": null, "hash": "h"})).expect("list");
    assert!(list.hosts.is_empty() && list.diagnostics.is_empty());
    let h = host(json!({"label": "x", "endpoints": null}));
    assert!(h.id.is_empty() && h.endpoints.is_empty());
    let d: HostDiagnostic =
        serde_json::from_value(json!({"severity": "fatal", "message": "m", "key": "a"}))
            .expect("diag");
    assert!(!d.is_error(), "unknown severity counts as a warning");
}

#[test]
fn put_payload_keeps_unknown_fields_and_drops_server_ones() {
    let sync = synced();
    let op = sync.rename(STUDIO, "Studio 2").expect("op");
    assert_eq!(op.method(), "hosts.put");
    let body = op.payload().expect("payload");
    let sent = &body["host"];
    assert_eq!(sent["id"], STUDIO);
    assert_eq!(sent["label"], "Studio 2");
    assert_eq!(sent["future"], json!({"k": [1, 2]}));
    assert_eq!(sent["icon"], "server");
    assert!(sent.get("updated_at").is_none());
    let new = HostOp::Put(Box::new(host(
        json!({"label": "n", "endpoints": ["n:7297"]}),
    )));
    assert!(new.payload().expect("p")["host"].get("id").is_none());
    let rm = HostOp::Remove(STUDIO.into());
    assert_eq!(rm.method(), "hosts.remove");
    assert_eq!(rm.payload().expect("p"), json!({"id": STUDIO}));
}

#[test]
fn apply_list_stores_hash_and_reports_the_diff() {
    let mut sync = synced();
    assert_eq!(sync.hash(), Some(HASH));
    let mut next = fixture();
    next.hosts[1].label = "studio-2".into();
    next.hosts.remove(0);
    next.hosts.push(host(
        json!({"id": "host:n", "label": "n", "endpoints": ["n"]}),
    ));
    next.hash = "h2".into();
    let d = sync.apply_list(next);
    assert_eq!(d.added[0].id, "host:n");
    assert_eq!(d.removed[0].id, ATTIC);
    assert_eq!(d.changed[0].label, "studio-2");
    assert_eq!(sync.hash(), Some("h2"));
}

#[test]
fn hosts_changed_relists_only_on_a_new_hash() {
    let sync = synced();
    assert!(!sync.on_hosts_changed(&json!({"hash": HASH})).expect("same"));
    assert!(
        sync.on_hosts_changed(&json!({"hash": "other"}))
            .expect("new")
    );
    assert!(
        HostSync::default()
            .on_hosts_changed(&json!({"hash": HASH}))
            .expect("x")
    );
    assert!(sync.on_hosts_changed(&json!({"hosts": []})).is_err());
}

#[test]
fn put_and_remove_results_patch_the_cache_and_forget_the_hash() {
    let mut sync = synced();
    let mut stored = sync.hosts()[1].clone();
    stored.label = "studio-2".into();
    sync.apply_put(PutResult {
        host: stored,
        hash: "h2".into(),
    });
    assert_eq!(sync.hosts()[1].label, "studio-2");
    assert_eq!(sync.hash(), None);
    assert!(
        sync.on_hosts_changed(&json!({"hash": "h2"}))
            .expect("relist")
    );
    sync.apply_list(fixture());
    let gone = RemoveResult {
        removed: false,
        hash: HASH.into(),
    };
    sync.apply_remove("host:none", &gone);
    assert_eq!(sync.hash(), Some(HASH), "nothing removed, hash still valid");
    sync.apply_remove(
        STUDIO,
        &RemoveResult {
            removed: true,
            ..gone
        },
    );
    assert_eq!(sync.hosts().len(), 1);
    assert_eq!(sync.hash(), None);
}

#[test]
fn local_checks_mirror_the_server() {
    let sync = synced();
    let bad = |label: &str| sync.rename(STUDIO, label);
    assert!(matches!(bad(""), Err(HostError::InvalidLabel(_))));
    assert!(matches!(bad(" x"), Err(HostError::InvalidLabel(_))));
    assert!(matches!(
        bad(&"a".repeat(65)),
        Err(HostError::InvalidLabel(_))
    ));
    assert!(bad(&"á".repeat(64)).is_ok(), "limit counts characters");
    assert!(matches!(bad("ATTIC"), Err(HostError::LabelTaken { by, .. }) if by == ATTIC));
    assert!(bad("STUDIO").is_ok(), "own label, other case");
    let none = host(json!({"label": "n", "endpoints": []}));
    assert!(matches!(sync.put(none), Err(HostError::NoEndpoints)));
}

#[test]
fn conflict_is_resolved_against_the_fresh_list() {
    let mut sync = synced();
    let edit = HostEdit::Rename {
        id: STUDIO.into(),
        label: "lab".into(),
    };
    assert!(sync.resolve(&edit).is_ok());
    // Server said `conflict`: someone took "lab" meanwhile. List again.
    let mut fresh = fixture();
    fresh.hosts.push(host(
        json!({"id": "host:lab", "label": "Lab", "endpoints": ["l"]}),
    ));
    fresh.hosts[1].icon = Some("laptop".into());
    sync.apply_list(fresh);
    assert!(matches!(
        sync.resolve(&edit),
        Err(HostError::LabelTaken { .. })
    ));
    // A rename that no longer clashes applies on top of the fresh host.
    let edit = HostEdit::Rename {
        id: STUDIO.into(),
        label: "den".into(),
    };
    let HostOp::Put(h) = sync.resolve(&edit).expect("op") else {
        panic!("expected put");
    };
    assert_eq!(
        (h.label.as_str(), h.icon.as_deref()),
        ("den", Some("laptop"))
    );
}

#[test]
fn plan_turns_local_edits_into_ops() {
    let mut sync = HostSync::default();
    sync.apply_list(HostList {
        hosts: vec![
            host(json!({"id": "a", "label": "A", "endpoints": ["a"], "x": 1})),
            host(json!({"id": "b", "label": "B", "endpoints": ["b"]})),
        ],
        ..HostList::default()
    });
    let mut desired = sync.hosts().to_vec();
    desired[0].label = "A2".into();
    desired.remove(1);
    desired.push(host(json!({"label": "N", "endpoints": ["n"]})));
    let ops = sync.plan(&desired).expect("plan");
    assert_eq!(ops.len(), 3);
    assert!(matches!(&ops[0], HostOp::Put(h) if h.label == "N"));
    assert!(matches!(&ops[1], HostOp::Put(h) if h.id == "a" && h.extra["x"] == 1));
    assert_eq!(ops[2], HostOp::Remove("b".into()));
    assert!(sync.plan(sync.hosts()).expect("noop").is_empty());
    assert_eq!(sync.hosts().len(), 2, "cache only changes via the server");
    desired[1].label = "a2".into();
    assert!(matches!(
        sync.plan(&desired),
        Err(HostError::LabelTaken { .. })
    ));
}

#[test]
fn declared_hosts_reject_edits() {
    let sync = synced();
    assert!(matches!(sync.remove(ATTIC), Err(HostError::ReadOnly(_))));
    assert!(matches!(
        sync.rename(ATTIC, "x"),
        Err(HostError::ReadOnly(_))
    ));
    assert!(matches!(sync.remove("zzz"), Err(HostError::Unknown(_))));
    assert!(matches!(sync.plan(&[]), Err(HostError::ReadOnly(_))));
    assert_eq!(
        sync.remove(STUDIO).expect("ok"),
        HostOp::Remove(STUDIO.into())
    );
}

#[test]
fn cache_round_trips_with_hash() {
    let cache = synced().cache().clone();
    let text = serde_json::to_string(&cache).expect("ser");
    assert!(text.contains(HASH));
    let back: HostCache = serde_json::from_str(&text).expect("de");
    assert_eq!(back, cache);
    let empty: HostCache = serde_json::from_str("{}").expect("de");
    assert_eq!(empty, HostCache::default());
}
