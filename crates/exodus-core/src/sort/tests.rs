use super::*;

fn names(items: &[SortItem], idx: &[usize]) -> Vec<String> {
    idx.iter().map(|&i| items[i].name.clone()).collect()
}

fn list(ns: &[&str]) -> Vec<SortItem> {
    ns.iter().map(|n| SortItem::named(n)).collect()
}

#[test]
fn manual_keeps_order() {
    let items = list(&["b", "a", "c"]);
    assert_eq!(order(SortMode::Manual, &items), vec![0, 1, 2]);
}

#[test]
fn name_is_natural_and_case_insensitive() {
    let items = list(&["aba10", "Aba2", "aba1", "ABA02", "api"]);
    let got = names(&items, &order(SortMode::Name, &items));
    assert_eq!(got, ["aba1", "Aba2", "ABA02", "aba10", "api"]);
}

#[test]
fn name_is_stable_for_equal_names() {
    let items = list(&["Tab", "tab", "TAB"]);
    assert_eq!(order(SortMode::Name, &items), vec![0, 1, 2]);
}

#[test]
fn huge_numbers_do_not_overflow() {
    let big = "x99999999999999999999999999";
    let bigger = "x100000000000000000000000000";
    assert_eq!(natural_cmp(big, bigger), Ordering::Less);
}

fn item(name: &str, level: ActivityLevel, last: Option<i64>) -> SortItem {
    SortItem {
        name: name.into(),
        level,
        last_activity_ms: last,
    }
}

#[test]
fn activity_orders_attention_working_then_recent() {
    use ActivityLevel::*;
    let items = vec![
        item("idle-old", Idle, Some(10)),
        item("working", Working, Some(5)),
        item("idle-new", Idle, Some(50)),
        item("blocked", Attention, Some(1)),
        item("idle-never", Idle, None),
        item("done-new", Attention, Some(99)),
    ];
    let got = names(&items, &order(SortMode::Activity, &items));
    assert_eq!(
        got,
        [
            "done-new",
            "blocked",
            "working",
            "idle-new",
            "idle-old",
            "idle-never"
        ]
    );
}

#[test]
fn activity_ties_follow_manual_order() {
    let items = list(&["z", "y", "x"]);
    assert_eq!(order(SortMode::Activity, &items), vec![0, 1, 2]);
}

#[test]
fn empty_list() {
    assert!(order(SortMode::Name, &[]).is_empty());
}

#[test]
fn move_item_cases() {
    let mut v = vec!['a', 'b', 'c', 'd'];
    assert!(move_item(&mut v, 0, 2));
    assert_eq!(v, ['b', 'c', 'a', 'd']);
    assert!(move_item(&mut v, 3, 0));
    assert_eq!(v, ['d', 'b', 'c', 'a']);
    assert!(move_item(&mut v, 1, 1));
    assert_eq!(v, ['d', 'b', 'c', 'a']);
    assert!(!move_item(&mut v, 4, 0));
    assert!(!move_item(&mut v, 0, 4));
    assert_eq!(v, ['d', 'b', 'c', 'a']);
}

#[test]
fn drag_in_name_mode_becomes_manual_from_the_screen_order() {
    let items = list(&["b2", "b10", "a"]);
    let view = order(SortMode::Name, &items);
    let mut manual = adopt_view_order(&items, &view);
    assert_eq!(names(&manual, &[0, 1, 2]), ["a", "b2", "b10"]);
    assert!(move_item(&mut manual, 2, 0));
    assert_eq!(names(&manual, &[0, 1, 2]), ["b10", "a", "b2"]);
}

#[test]
fn reconcile_keeps_known_drops_gone_appends_new() {
    let s = |v: &[&str]| v.iter().map(|x| (*x).to_owned()).collect::<Vec<_>>();
    let got = reconcile_manual(&s(&["c", "x", "a"]), &s(&["a", "b", "c"]));
    assert_eq!(got, s(&["c", "a", "b"]));
}
