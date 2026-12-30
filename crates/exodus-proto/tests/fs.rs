//! Files through a `com.superlogical.fs.fs` block (tar up and down)
//! against an isolated server. Absolute paths under the server's own temp
//! folder: never `~`, which is the owner's home.

#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

use crate::support;

use std::os::unix::fs::PermissionsExt as _;
use std::path::Path;

use exodus_proto::TarShape;
use support::*;

/// A tar with `files` (relative paths) and the folders that hold them.
fn tar_of(files: &[(&str, &[u8])]) -> (Vec<u8>, TarShape) {
    let mut b = tar::Builder::new(Vec::new());
    let mut dirs: Vec<String> = Vec::new();
    let mut size = 0u64;
    for (path, bytes) in files {
        let parts: Vec<&str> = path.split('/').collect();
        for n in 1..parts.len() {
            let dir = parts[..n].join("/");
            if !dirs.contains(&dir) {
                let mut h = tar::Header::new_gnu();
                h.set_entry_type(tar::EntryType::Directory);
                h.set_mode(0o755);
                h.set_size(0);
                b.append_data(&mut h, format!("{dir}/"), std::io::empty())
                    .unwrap();
                dirs.push(dir);
            }
        }
        let mut h = tar::Header::new_gnu();
        h.set_mode(0o644);
        h.set_size(bytes.len() as u64);
        b.append_data(&mut h, path, *bytes).unwrap();
        size += bytes.len() as u64;
    }
    let roots = files
        .iter()
        .map(|(p, _)| p.split('/').next().unwrap())
        .collect::<std::collections::BTreeSet<_>>()
        .len();
    let shape = TarShape {
        roots,
        entries: dirs.len() + files.len(),
        size,
    };
    (b.into_inner().unwrap(), shape)
}

fn names(tar: &[u8]) -> Vec<String> {
    let mut a = tar::Archive::new(tar);
    let mut out: Vec<String> = a
        .entries()
        .unwrap()
        .map(|e| {
            let path = e.unwrap().path().unwrap().to_string_lossy().into_owned();
            path.trim_end_matches('/').to_owned()
        })
        .collect();
    out.sort();
    out
}

#[test]
fn a_tar_goes_up_merging_folders_and_comes_back_down() {
    let server = RexServer::start();
    let c = server.control();
    let (session, _) = sh_session(&c);
    let fs = block_on(c.new_fs_block(&session)).unwrap();
    let cfg = server.dir().join("cfg");
    std::fs::create_dir_all(&cfg).unwrap();
    let dest = format!("{}/", cfg.display());
    let (tar, shape) = tar_of(&[
        ("exodus/moses/AGENTS.md", b"rules v1"),
        ("exodus/moses/SOUL.md", b"soul"),
    ]);
    block_on(c.fs_upload(&session, &fs, &dest, tar, shape)).unwrap();
    // Second upload: merges into the folders, replaces a file it carries
    // and leaves the mode of a folder already there alone.
    let private = std::fs::Permissions::from_mode(0o700);
    std::fs::set_permissions(cfg.join("exodus"), private).unwrap();
    let (tar, shape) = tar_of(&[("exodus/moses/AGENTS.md", b"rules v2")]);
    block_on(c.fs_upload(&session, &fs, &dest, tar, shape)).unwrap();
    let home = cfg.join("exodus/moses");
    assert_eq!(std::fs::read(home.join("AGENTS.md")).unwrap(), b"rules v2");
    assert_eq!(std::fs::read(home.join("SOUL.md")).unwrap(), b"soul");
    let mode = std::fs::metadata(cfg.join("exodus"))
        .unwrap()
        .permissions()
        .mode();
    assert_eq!(mode & 0o777, 0o700);

    let paths = [home.display().to_string()];
    let tar = block_on(c.fs_download(&session, &fs, &paths, true)).unwrap();
    assert_eq!(names(&tar), ["moses", "moses/AGENTS.md", "moses/SOUL.md"]);
    block_on(c.close_block(&session, &fs)).unwrap();
}

#[test]
fn a_missing_path_fails_the_download() {
    let server = RexServer::start();
    let c = server.control();
    let (session, _) = sh_session(&c);
    let fs = block_on(c.new_fs_block(&session)).unwrap();
    let missing = server.dir().join("nothing-here");
    let paths = [missing.display().to_string()];
    assert!(block_on(c.fs_download(&session, &fs, &paths, true)).is_err());
    assert!(!Path::new(&missing).exists());
}

#[test]
fn list_dir_with_a_prefix_finds_one_name() {
    let server = RexServer::start();
    let c = server.control();
    let (session, block) = sh_session(&c);
    let bin = server.dir().join("bin");
    std::fs::create_dir_all(&bin).unwrap();
    for name in ["exodus", "Exodus-old", "other"] {
        std::fs::write(bin.join(name), b"").unwrap();
    }
    let path = bin.display().to_string();
    let found = block_on(c.list_dir_prefix(&session, &block, &path, "exodus")).unwrap();
    let mut names: Vec<_> = found.entries.into_iter().map(|e| e.name).collect();
    names.sort();
    assert_eq!(names, ["Exodus-old", "exodus"]);
}
