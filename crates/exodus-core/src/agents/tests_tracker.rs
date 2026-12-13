use super::*;

fn rep(state: &str) -> StatusReport {
    StatusReport {
        state: state.into(),
        app: Some("claude".into()),
        msg: Some("m".into()),
        ..StatusReport::default()
    }
}

fn blocked(kind: &str) -> StatusReport {
    StatusReport {
        kind: Some(kind.into()),
        ..rep("blocked")
    }
}

fn key(tab: &str) -> TabKey {
    TabKey::new("desktop", "s1", tab)
}

fn setup() -> (AgentTracker<ManualClock>, ManualClock) {
    let clock = ManualClock::new(1_000);
    (AgentTracker::new(clock.clone()), clock)
}

#[test]
fn working_then_done_tracks_time_and_history() {
    let (mut t, clock) = setup();
    let k = key("a");
    let up = t.on_status_changed(&k, &rep("working"));
    assert!(up.notification.is_none());
    assert!(matches!(up.history[0], HistoryEvent::Started(_)));
    clock.advance(90_000);
    let v = t.view(&k).unwrap();
    assert_eq!((v.phase, v.elapsed_ms), (Phase::Working, Some(90_000)));
    assert_eq!(v.attention, Attention::None);

    clock.advance(30_000);
    let up = t.on_status_changed(&k, &rep("done"));
    let n = up.notification.unwrap();
    assert_eq!(
        (n.kind, n.title.as_str(), n.body.as_str()),
        (NotifyKind::Done, "claude", "m")
    );
    let HistoryEvent::Finished(run) = &up.history[0] else {
        panic!("no run")
    };
    assert_eq!(
        (run.started_ms, run.ended_ms, run.duration_ms()),
        (1_000, Some(121_000), Some(120_000))
    );
    assert_eq!(run.state, Phase::Done);
    clock.advance(60_000);
    let v = t.view(&k).unwrap();
    assert_eq!(
        (v.attention, v.elapsed_ms),
        (Attention::DoneUnseen, Some(120_000))
    );
}

#[test]
fn done_clears_when_the_tab_is_focused() {
    let (mut t, _) = setup();
    let (a, b) = (key("a"), key("b"));
    t.on_status_changed(&a, &rep("working"));
    t.on_status_changed(&a, &rep("done"));
    assert_eq!(t.attention_in_session("desktop", "s1"), 1);
    t.set_focus(Some(b));
    assert_eq!(t.attention_on_host("desktop"), 1);
    t.set_focus(Some(a.clone()));
    assert_eq!(t.view(&a).unwrap().attention, Attention::None);
    assert_eq!(t.attention_on_host("desktop"), 0);
}

#[test]
fn done_stays_unseen_while_the_window_is_inactive() {
    let (mut t, _) = setup();
    let a = key("a");
    t.set_focus(Some(a.clone()));
    t.set_window_active(false);
    t.on_status_changed(&a, &rep("working"));
    let up = t.on_status_changed(&a, &rep("done"));
    assert!(up.notification.is_some());
    assert_eq!(t.view(&a).unwrap().attention, Attention::DoneUnseen);
    t.set_window_active(true);
    assert_eq!(t.view(&a).unwrap().attention, Attention::None);
}

#[test]
fn focused_tab_in_active_window_does_not_notify() {
    let (mut t, _) = setup();
    let a = key("a");
    t.set_focus(Some(a.clone()));
    t.on_status_changed(&a, &rep("working"));
    let up = t.on_status_changed(&a, &blocked("permission"));
    assert!(up.notification.is_none());
    assert_eq!(t.view(&a).unwrap().attention, Attention::Blocked);
    let up = t.on_status_changed(&a, &rep("done"));
    assert!(up.notification.is_none());
    assert_eq!(t.view(&a).unwrap().attention, Attention::None);
    assert!(t.on_bell(&a).is_none());
}

#[test]
fn blocked_notifies_once_per_transition() {
    let (mut t, _) = setup();
    let a = key("a");
    t.on_status_changed(&a, &rep("working"));
    let up = t.on_status_changed(&a, &blocked("permission"));
    assert_eq!(
        up.notification.unwrap().kind,
        NotifyKind::Blocked(BlockKind::Permission)
    );
    // Same state again (new msg only): nothing.
    let again = StatusReport {
        msg: Some("other".into()),
        ..blocked("permission")
    };
    assert_eq!(t.on_status_changed(&a, &again), Update::default());
    // Another kind is a new transition.
    let up = t.on_status_changed(&a, &blocked("question"));
    assert_eq!(
        up.notification.unwrap().kind,
        NotifyKind::Blocked(BlockKind::Question)
    );
    // Back to working and blocked again notifies again.
    t.on_status_changed(&a, &rep("working"));
    assert!(
        t.on_status_changed(&a, &blocked("auth"))
            .notification
            .is_some()
    );
}

#[test]
fn blocked_run_continues_the_same_history_row() {
    let (mut t, clock) = setup();
    let a = key("a");
    t.on_status_changed(&a, &rep("working"));
    clock.advance(10);
    let up = t.on_status_changed(&a, &blocked("permission"));
    let HistoryEvent::Started(run) = &up.history[0] else {
        panic!("no run")
    };
    assert_eq!((run.started_ms, run.state), (1_000, Phase::Blocked));
}

#[test]
fn error_notifies_and_keeps_attention() {
    let (mut t, _) = setup();
    let a = key("a");
    t.on_status_changed(&a, &rep("working"));
    let up = t.on_status_changed(&a, &rep("error"));
    assert_eq!(up.notification.unwrap().kind, NotifyKind::Error);
    t.set_focus(Some(a.clone()));
    assert_eq!(t.view(&a).unwrap().attention, Attention::Error);
    t.on_status_changed(&a, &rep("idle"));
    assert_eq!(t.view(&a).unwrap().attention, Attention::None);
}

#[test]
fn removal_ends_the_run_but_keeps_an_unseen_done() {
    let (mut t, clock) = setup();
    let (a, b) = (key("a"), key("b"));
    t.on_status_changed(&a, &rep("working"));
    clock.advance(5);
    let up = t.on_status_removed(&a, &[String::new()]);
    let HistoryEvent::Finished(run) = &up.history[0] else {
        panic!("no run")
    };
    assert_eq!((run.state, run.duration_ms()), (Phase::Idle, Some(5)));
    assert_eq!(t.view(&a).unwrap().phase, Phase::Idle);

    t.on_status_changed(&b, &rep("working"));
    t.on_status_changed(&b, &rep("done"));
    assert_eq!(t.on_status_removed(&b, &[String::new()]), Update::default());
    assert_eq!(t.view(&b).unwrap().attention, Attention::DoneUnseen);
    // Sub-task records are ignored.
    let sub = StatusReport {
        id: "t1".into(),
        ..rep("working")
    };
    assert_eq!(t.on_status_changed(&a, &sub), Update::default());
    assert_eq!(t.on_status_removed(&a, &["t1".into()]), Update::default());
}

#[test]
fn one_shot_done_makes_a_zero_length_run() {
    let (mut t, _) = setup();
    let up = t.on_status_changed(&key("a"), &rep("done"));
    let HistoryEvent::Finished(run) = &up.history[0] else {
        panic!("no run")
    };
    assert_eq!(run.duration_ms(), Some(0));
}

#[test]
fn bell_and_desktop_notifications() {
    let (mut t, clock) = setup();
    let (a, b) = (key("a"), key("b"));
    t.set_focus(Some(b.clone()));
    let n = t.on_bell(&a).unwrap();
    assert_eq!((n.kind, n.key.clone()), (NotifyKind::Bell, a.clone()));
    assert!(t.view(&a).unwrap().unseen_bell);
    clock.advance(1_000);
    assert!(t.on_bell(&a).is_none());
    clock.advance(10_000);
    assert!(t.on_bell(&a).is_some());

    let n = t.on_desktop_notification(&a, "Build", "ok").unwrap();
    assert_eq!(
        (n.kind, n.title.as_str(), n.body.as_str()),
        (NotifyKind::Desktop, "Build", "ok")
    );
    assert!(t.on_desktop_notification(&a, "Build", "ok").is_none());
    assert!(t.on_desktop_notification(&a, "Build", "other").is_some());
    t.set_focus(Some(a.clone()));
    assert!(!t.view(&a).unwrap().unseen_bell);
}

#[test]
fn attention_aggregates_by_session_and_host() {
    let (mut t, _) = setup();
    let a = key("a");
    let b = TabKey::new("desktop", "s2", "b");
    let c = TabKey::new("vps", "s1", "c");
    for k in [&a, &b, &c] {
        t.on_status_changed(k, &blocked("permission"));
    }
    assert_eq!(t.attention_in_session("desktop", "s1"), 1);
    assert_eq!(t.attention_on_host("desktop"), 2);
    assert_eq!(t.attention_on_host("vps"), 1);
    assert_eq!(t.attention_on_host("other"), 0);
}

#[test]
fn forget_closes_the_run() {
    let (mut t, clock) = setup();
    let a = key("a");
    t.on_status_changed(&a, &rep("working"));
    clock.advance(7);
    let up = t.forget(&a);
    assert!(matches!(&up.history[0], HistoryEvent::Finished(r) if r.duration_ms() == Some(7)));
    assert!(t.view(&a).is_none());
}

#[test]
fn phase_since_marks_when_blocked_began() {
    let (mut t, clock) = setup();
    let k = key("w");
    t.on_status_changed(&k, &rep("working"));
    clock.advance(10_000);
    t.on_status_changed(&k, &blocked("question"));
    clock.advance(5_000);
    let v = t.view(&k).unwrap();
    assert_eq!(v.phase_since_ms, Some(11_000));
    assert_eq!(v.elapsed_ms, Some(15_000));
}
