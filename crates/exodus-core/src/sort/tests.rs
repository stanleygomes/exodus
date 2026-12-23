use super::*;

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
fn levels_sort_most_urgent_first() {
    use ActivityLevel::*;
    let mut v = vec![Idle, Attention, Working];
    v.sort();
    assert_eq!(v, [Attention, Working, Idle]);
}
