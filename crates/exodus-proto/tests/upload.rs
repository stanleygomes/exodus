//! Upload to the terminal's machine (`terminal.upload_begin` +
//! `rex.data.bytes.v1`) against an isolated server.

#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

use crate::support;

use std::path::Path;
use std::time::Duration;

use exodus_proto::{DataEvent, UploadSource};
use support::*;

#[test]
fn uploaded_files_arrive_and_their_paths_are_typed() {
    let server = RexServer::start();
    let c = server.control();
    let (session, block) = sh_session(&c);
    let stream = open_stream(&c, &session, &block);
    assert!(matches!(next_data(&stream), DataEvent::Snapshot(_)));
    drain_idle(&stream, Duration::from_millis(300));
    // Larger than one data message, so it goes in several.
    let big: Vec<u8> = (0..200_000u32).map(|i| (i % 251) as u8).collect();
    let files = vec![
        UploadSource::from_bytes("a b.txt", b"conteudo-a".to_vec()),
        UploadSource::from_bytes("big.bin", big.clone()),
    ];
    block_on(c.upload_files(&session, &block, files)).unwrap();
    // Rex types the paths in batch order, escaped for the shell.
    let typed = String::from_utf8_lossy(&read_until(&stream, b"big.bin ")).into_owned();
    let a = typed.find(r"a\ b.txt").expect("first path typed");
    assert!(a < typed.find("big.bin").unwrap(), "batch order: {typed:?}");
    let uploads = server.dir().join("state/uploads");
    assert_eq!(find(&uploads, "a b.txt"), b"conteudo-a");
    assert_eq!(find(&uploads, "big.bin"), big);
}

/// Contents of the file called `name` somewhere under `dir`.
fn find(dir: &Path, name: &str) -> Vec<u8> {
    search(dir, name).unwrap_or_else(|| panic!("{name} not under {}", dir.display()))
}

fn search(dir: &Path, name: &str) -> Option<Vec<u8>> {
    std::fs::read_dir(dir).ok()?.find_map(|entry| {
        let path = entry.ok()?.path();
        if path.is_dir() {
            search(&path, name)
        } else if path.file_name().is_some_and(|n| n == name) {
            std::fs::read(path).ok()
        } else {
            None
        }
    })
}

#[test]
fn a_short_upload_fails() {
    let server = RexServer::start();
    let c = server.control();
    let (session, block) = sh_session(&c);
    let mut short = UploadSource::from_bytes("x.txt", b"abc".to_vec());
    short.size = 10;
    let err = block_on(c.upload_files(&session, &block, vec![short])).unwrap_err();
    assert!(
        matches!(err, exodus_proto::Error::Closed { code, .. } if code != 1000),
        "{err}"
    );
}
