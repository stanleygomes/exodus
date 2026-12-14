use std::fs;
use std::time::Duration;

use super::super::{
    External, ManualClock, NoteError, NoteSession, NoteStore, Resolution, SaveOutcome,
};

fn store() -> (tempfile::TempDir, NoteStore) {
    let dir = tempfile::tempdir().expect("tempdir");
    let store = NoteStore::new(dir.path().join("notes")).expect("store");
    (dir, store)
}

#[test]
fn create_is_unique_and_safe() {
    let (_d, s) = store();
    let a = s.create("Ideias").expect("a");
    let b = s.create("Ideias").expect("b");
    let c = s.create("x/../y").expect("c");
    assert_eq!(a.id, "Ideias");
    assert_eq!(b.id, "Ideias 2");
    assert_eq!(c.id, "x-..-y");
    assert!(matches!(s.create("..."), Err(NoteError::InvalidName(_))));
    assert!(matches!(s.read("../etc"), Err(NoteError::InvalidName(_))));
}

#[test]
fn list_has_title_preview_and_modification_order() {
    let (_d, s) = store();
    s.write("older", "# Title A\n\nfirst body line\nmore")
        .expect("w");
    s.write("plain", "no heading here").expect("w");
    let old = fs::File::options()
        .write(true)
        .open(s.path("older").expect("p"))
        .expect("open");
    old.set_modified(std::time::SystemTime::UNIX_EPOCH)
        .expect("mtime");
    let list = s.list().expect("list");
    assert_eq!(list[0].id, "plain");
    assert_eq!(list[0].title, "no heading here", "first line is the title");
    assert_eq!(list[0].preview, "");
    assert_eq!(list[1].title, "Title A");
    assert_eq!(list[1].preview, "first body line");
}

#[test]
fn rename_follows_title_and_never_overwrites() {
    let (_d, s) = store();
    let a = s.create("One").expect("a");
    s.create("Two").expect("b");
    assert!(matches!(
        s.rename(&a.id, "Two"),
        Err(NoteError::AlreadyExists(_))
    ));
    let id = s.rename(&a.id, "Three").expect("rename");
    assert_eq!(id, "Three");
    assert!(s.read("One").is_err());
    assert!(s.read("Three").expect("read").starts_with("# Three\n"));
    assert_eq!(s.read("Two").expect("two"), "# Two\n\n");
}

#[test]
fn delete_moves_to_trash_without_clobbering() {
    let (d, s) = store();
    for _ in 0..2 {
        let n = s.create("Gone").expect("c");
        s.delete(&n.id).expect("delete");
    }
    assert!(s.list().expect("list").is_empty());
    let trash = d.path().join("notes/.trash");
    assert_eq!(fs::read_dir(trash).expect("dir").count(), 2);
    assert!(matches!(s.delete("Gone"), Err(NoteError::NotFound(_))));
}

#[test]
fn write_is_atomic_and_leaves_no_temp_files() {
    let (d, s) = store();
    s.write("n", "abc").expect("w");
    s.write("n", "abcdef").expect("w");
    let names: Vec<_> = fs::read_dir(d.path().join("notes"))
        .expect("dir")
        .map(|e| e.expect("e").file_name())
        .collect();
    assert_eq!(names.len(), 1);
    assert_eq!(s.read("n").expect("r"), "abcdef");
}

#[test]
fn search_matches_title_and_content() {
    let (_d, s) = store();
    s.write("a", "# Compras\n\nleite e pão").expect("w");
    s.write("b", "# Ideias\n\ncompras de natal").expect("w");
    s.write("c", "# Outra\n\nnada").expect("w");
    let ids: Vec<_> = s
        .search("compras")
        .expect("s")
        .into_iter()
        .map(|n| n.id)
        .collect();
    assert_eq!(ids, ["a", "b"]);
    assert_eq!(s.search("natal ideias").expect("s").len(), 1);
    assert!(s.search("zzz").expect("s").is_empty());
}

fn open(s: &NoteStore, clock: &ManualClock) -> NoteSession<ManualClock> {
    s.write("n", "v1").expect("w");
    NoteSession::open(s.clone(), "n", clock.clone()).expect("open")
}

#[test]
fn autosave_debounces_edits() {
    let (_d, s) = store();
    let clock = ManualClock::new();
    let mut n = open(&s, &clock);
    n.edit("v2");
    assert_eq!(n.tick().expect("t"), SaveOutcome::Waiting);
    clock.advance(Duration::from_millis(400));
    n.edit("v3");
    clock.advance(Duration::from_millis(400));
    assert_eq!(n.tick().expect("t"), SaveOutcome::Waiting);
    assert_eq!(s.read("n").expect("r"), "v1");
    clock.advance(Duration::from_millis(100));
    assert_eq!(n.tick().expect("t"), SaveOutcome::Saved);
    assert_eq!(s.read("n").expect("r"), "v3");
    assert_eq!(n.tick().expect("t"), SaveOutcome::Idle);
    n.edit("v4");
    assert_eq!(n.flush().expect("f"), SaveOutcome::Saved);
}

#[test]
fn own_save_is_not_an_external_change() {
    let (_d, s) = store();
    let clock = ManualClock::new();
    let mut n = open(&s, &clock);
    n.edit("mine");
    n.flush().expect("f");
    assert_eq!(n.check_external().expect("c"), External::Unchanged);
}

#[test]
fn external_edit_reloads_when_clean() {
    let (_d, s) = store();
    let clock = ManualClock::new();
    let mut n = open(&s, &clock);
    s.write("n", "from outside").expect("w");
    assert_eq!(
        n.check_external().expect("c"),
        External::Reloaded("from outside".into())
    );
    assert_eq!(n.content(), "from outside");
    assert!(!n.is_dirty());
    fs::remove_file(s.path("n").expect("p")).expect("rm");
    assert_eq!(n.check_external().expect("c"), External::Removed);
}

#[test]
fn external_edit_with_local_edits_is_a_conflict() {
    let (_d, s) = store();
    let clock = ManualClock::new();
    let mut n = open(&s, &clock);
    n.edit("local");
    s.write("n", "remote").expect("w");
    assert_eq!(
        n.check_external().expect("c"),
        External::Conflict {
            disk: "remote".into()
        }
    );
    clock.advance(Duration::from_secs(5));
    assert_eq!(n.tick().expect("t"), SaveOutcome::Conflict);
    assert_eq!(s.read("n").expect("r"), "remote");
    n.resolve(Resolution::KeepMine).expect("r");
    assert_eq!(s.read("n").expect("r"), "local");
    assert!(!n.has_conflict());
}

#[test]
fn conflict_found_at_save_time_and_use_disk() {
    let (_d, s) = store();
    let clock = ManualClock::new();
    let mut n = open(&s, &clock);
    n.edit("local");
    s.write("n", "remote").expect("w");
    assert_eq!(n.flush().expect("f"), SaveOutcome::Conflict);
    assert!(n.has_conflict());
    n.resolve(Resolution::UseDisk).expect("r");
    assert_eq!(n.content(), "remote");
    assert!(!n.is_dirty() && !n.has_conflict());
}

#[test]
fn summary_and_head_read_only_the_start() {
    let (_d, s) = store();
    let big = format!("# Big\n\nfirst\n{}", "é".repeat(2_000_000));
    s.write("big", &big).expect("write");
    let summary = s.summary("big").expect("summary");
    assert_eq!(
        (summary.title.as_str(), summary.preview.as_str()),
        ("Big", "first")
    );
    // 13 bytes of header, then 2-byte characters: an odd limit splits one.
    let head = s.read_head("big", 20).expect("head");
    assert_eq!(head, format!("# Big\n\nfirst\n{}", "é".repeat(3)));
    assert!(matches!(
        s.read_head("nope", 9),
        Err(NoteError::NotFound(_))
    ));
}

#[test]
fn blank_note_is_empty_numbered_and_titled_by_its_first_line() {
    let (_d, s) = store();
    let a = s.create_blank("New note").expect("a");
    let b = s.create_blank("New note").expect("b");
    assert_eq!((a.as_str(), b.as_str()), ("New note", "New note 2"));
    assert_eq!(s.read(&a).expect("read"), "");
    assert_eq!(s.summary(&a).expect("s").title, "", "empty note: no title");
    s.write(&a, "\n## Groceries\n\nmilk").expect("w");
    let summary = s.summary(&a).expect("s");
    assert_eq!(
        (summary.title.as_str(), summary.preview.as_str()),
        ("Groceries", "milk")
    );
}
