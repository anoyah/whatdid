use super::*;
use std::fs;
use tempfile::tempdir;

fn start(root: &Path, mode: Mode) -> Observation {
    Observation::begin(root, &[], true, mode).unwrap()
}

#[test]
fn rename_is_two_observations_without_attribution() {
    let dir = tempdir().unwrap();
    let root = dir.path();
    fs::write(root.join("old"), "abc").unwrap();
    let scan = start(root, Mode::Hash);
    fs::rename(root.join("old"), root.join("new")).unwrap();
    let files = scan.finish(|| false);
    assert_eq!(
        (
            files.added,
            files.deleted,
            files.modified,
            files.delta_bytes
        ),
        (1, 1, 0, 0)
    );
    assert_eq!(files.changes[0].after_hash, files.changes[1].before_hash);
}

#[test]
fn metadata_uses_logical_sizes_and_relative_paths() {
    let d = tempdir().unwrap();
    let p = d.path();
    fs::write(p.join("old"), "123456").unwrap();
    fs::write(p.join("same"), "1").unwrap();
    let scan = start(p, Mode::Metadata);
    fs::remove_file(p.join("old")).unwrap();
    fs::write(p.join("empty"), "").unwrap();
    fs::write(p.join("same"), "longer").unwrap();
    let files = scan.finish(|| false);
    assert_eq!(
        (
            files.added,
            files.modified,
            files.deleted,
            files.delta_bytes
        ),
        (1, 1, 1, -1)
    );
    assert_eq!(files.changes[0].path, "empty");
    assert_eq!(files.changes[0].after_bytes, Some(0));
    assert_eq!(files.changes[0].before_bytes, None);
    assert!(
        files
            .changes
            .iter()
            .all(|c| c.before_hash.is_none() && c.after_hash.is_none() && c.diff.is_none())
    );
}

#[test]
fn metadata_preserves_mtime_and_skips_hidden_subtrees_on_either_side() {
    let d = tempdir().unwrap();
    let root = d.path();
    for folder in ["before", "after"] {
        fs::create_dir(root.join(folder)).unwrap();
        fs::write(root.join(folder).join("item"), b"x").unwrap();
    }
    let item = root.join("多字节");
    fs::write(&item, b"abc").unwrap();
    let rules = root.join(".gitignore");
    fs::write(&rules, "before/\n").unwrap();
    let scan = start(root, Mode::Metadata);
    fs::write(rules, "after/\n").unwrap();
    fs::File::options()
        .write(true)
        .open(&item)
        .unwrap()
        .set_modified(std::time::SystemTime::UNIX_EPOCH + Duration::from_secs(1_000_000_000))
        .unwrap();
    let report = scan.finish(|| false);
    assert_eq!((report.added, report.modified, report.deleted), (0, 2, 0));
    assert_eq!(report.changes[1].path, "多字节");
    assert_eq!(report.changes[1].delta_bytes, 0);
    let empty = tempdir().unwrap();
    assert_eq!(
        start(empty.path(), Mode::Metadata)
            .finish(|| true)
            .scan_errors,
        1
    );
}

#[cfg(target_os = "linux")]
#[test]
fn deleted_metadata_names_preserve_distinct_raw_bytes() {
    use std::os::unix::ffi::OsStrExt;
    let dir = tempdir().unwrap();
    let paths = [b"x\xfe", b"x\xff"].map(|name| dir.path().join(std::ffi::OsStr::from_bytes(name)));
    for path in &paths {
        fs::write(path, b"abc").unwrap();
    }
    let scan = start(dir.path(), Mode::Metadata);
    for path in paths {
        fs::remove_file(path).unwrap();
    }
    let report = scan.finish(|| false);
    let mut ids: Vec<_> = report
        .changes
        .iter()
        .map(|c| c.path_bytes_hex.as_deref().unwrap())
        .collect();
    ids.sort_unstable();
    assert_eq!(ids, ["78fe", "78ff"]);
    assert_eq!((report.deleted, report.delta_bytes), (2, -6));
}

#[test]
fn hashes_detect_equal_size_and_timestamp() {
    let d = tempdir().unwrap();
    let path = d.path().join("item");
    fs::write(&path, "abc").unwrap();
    let time = path.metadata().unwrap().modified().unwrap();
    let scan = start(d.path(), Mode::Hash);
    fs::write(&path, "xyz").unwrap();
    fs::File::options()
        .write(true)
        .open(&path)
        .unwrap()
        .set_modified(time)
        .unwrap();
    let files = scan.finish(|| false);
    assert_eq!(files.modified, 1);
    let change = &files.changes[0];
    assert_eq!(change.delta_bytes, 0);
    assert_eq!(
        change.before_hash.as_deref(),
        Some("6437b3ac38465133ffb63b75273a8db548c558465d79db03fd359c6cd5bd9d85")
    );
    assert_ne!(change.before_hash, change.after_hash);
    assert!(change.diff.is_none());
    let scan = start(d.path(), Mode::Hash);
    fs::write(&path, "xyz").unwrap();
    assert!(scan.finish(|| false).changes.is_empty());
}

#[test]
fn nested_ignore_negation_and_explicit_exclusions() {
    let d = tempdir().unwrap();
    let root = d.path();
    for dir in ["sub", "build", ".git"] {
        fs::create_dir(root.join(dir)).unwrap();
    }
    fs::write(root.join(".gitignore"), "*.log\nbuild/\n").unwrap();
    fs::write(root.join("sub/.gitignore"), "!keep.log\n").unwrap();
    let scan = Observation::begin(
        root,
        &["*.tmp".into(), "cache/".into()],
        true,
        Mode::Metadata,
    )
    .unwrap();
    let all = Observation::begin(root, &[], false, Mode::Metadata).unwrap();
    fs::create_dir(root.join("cache")).unwrap();
    for file in [
        "a.log",
        "sub/a.log",
        "sub/keep.log",
        ".hidden",
        "cache/index",
        "build/out",
        "sub/test.tmp",
        ".git/config",
    ] {
        fs::write(root.join(file), "a").unwrap();
    }
    let files = scan.finish(|| false);
    assert_eq!(
        files
            .changes
            .iter()
            .map(|c| c.path.as_str())
            .collect::<Vec<_>>(),
        [".hidden", "sub/keep.log"]
    );
    assert_eq!(all.finish(|| false).added, 7);
}

#[test]
fn changed_ignore_rules_do_not_invent_deletions() {
    let d = tempdir().unwrap();
    let p = d.path();
    fs::write(p.join("secret"), "private").unwrap();
    let scan = start(p, Mode::Diff);
    fs::write(p.join(".gitignore"), "secret\n").unwrap();
    let files = scan.finish(|| false);
    assert_eq!(files.deleted, 0);
    assert_eq!(files.added, 1);
    assert_eq!(files.changes[0].path, ".gitignore");
    let scan = start(p, Mode::Diff);
    fs::write(p.join(".gitignore"), "").unwrap();
    assert_eq!(scan.finish(|| false).added, 0);
}

#[test]
fn diff_omissions_and_context() {
    let d = tempdir().unwrap();
    let p = d.path();
    fs::write(p.join("text"), "hello\nold\n").unwrap();
    let scan = start(p, Mode::Diff);
    fs::write(p.join("binary"), [0, 1, 2]).unwrap();
    fs::write(p.join("large"), vec![b'x'; 65537]).unwrap();
    fs::write(p.join("text"), "hello\nnew\n").unwrap();
    let files = scan.finish(|| false);
    assert_eq!(files.changes[0].diff_omitted, Some("binary"));
    assert_eq!(files.changes[1].diff_omitted, Some("file_too_large"));
    assert!(files.changes[1].after_hash.is_some());
    assert_eq!(
        files.changes[2].diff.as_deref(),
        Some("@@ -1,2 +1,2 @@\n hello\n-old\n+new\n")
    );
}

#[test]
fn missing_root_and_cancellation_are_partial() {
    let d = tempdir().unwrap();
    fs::write(d.path().join("item"), "existing").unwrap();
    let scan = start(d.path(), Mode::Metadata);
    let cancelled = start(d.path(), Mode::Metadata).finish(|| true);
    assert!(cancelled.scan_errors > 0 && cancelled.changes.is_empty());
    d.close().unwrap();
    let files = scan.finish(|| false);
    assert!(files.scan_errors > 0 && files.changes.is_empty());
}

#[cfg(unix)]
#[test]
fn ignores_links() {
    use std::os::unix::fs::symlink;
    let d = tempdir().unwrap();
    let outside = tempdir().unwrap();
    fs::write(outside.path().join("x"), "private").unwrap();
    let scan = start(d.path(), Mode::Diff);
    symlink(outside.path(), d.path().join("dir")).unwrap();
    symlink(outside.path().join("x"), d.path().join("file")).unwrap();
    assert!(scan.finish(|| false).changes.is_empty());
}

#[cfg(unix)]
#[test]
fn preserves_non_utf8_identity() {
    use std::os::unix::ffi::OsStrExt;
    let path = Path::new(std::ffi::OsStr::from_bytes(b"x\xff"));
    let mut files = FileImpact::default();
    let mut budget = 1024;
    let entry = Entry {
        size: 2,
        modified: None,
        hash: None,
        text: Err("not_requested"),
    };
    record(&mut files, path, None, Some(entry), &mut budget);
    assert_eq!(files.changes[0].path_bytes_hex.as_deref(), Some("78ff"));
}

#[cfg(target_os = "linux")]
#[test]
fn non_utf8_on_disk() {
    use std::os::unix::ffi::OsStrExt;
    let d = tempdir().unwrap();
    let scan = start(d.path(), Mode::Diff);
    fs::write(d.path().join(std::ffi::OsStr::from_bytes(b"x\xff")), "hi").unwrap();
    let files = scan.finish(|| false);
    assert_eq!(files.added, 1);
    assert_eq!(files.changes[0].path_bytes_hex.as_deref(), Some("78ff"));
}
