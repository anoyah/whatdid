use super::Mode;
use ignore::gitignore::{Gitignore, GitignoreBuilder};
use std::{
    collections::{BTreeMap, HashMap, HashSet},
    fs::{self, File, Metadata, OpenOptions},
    io::{self, Read},
    path::{Path, PathBuf},
    time::SystemTime,
};

const TEXT_LIMIT: u64 = 64 * 1024;
const TEXT_BUDGET: usize = 8 * 1024 * 1024;

pub(super) struct Scope {
    pub root: PathBuf,
    pub exclude: Gitignore,
    pub gitignore: bool,
    pub mode: Mode,
}

#[derive(Default)]
pub(super) struct Snapshot {
    // Keys consist exclusively of joined read_dir names, with no aliases
    // such as "." or repeated separators. Compare native units directly.
    pub entries: BTreeMap<std::ffi::OsString, Entry>,
    pub skipped: HashSet<PathBuf>,
    pub errors: usize,
}

pub(super) struct Entry {
    pub size: u64,
    pub modified: Option<SystemTime>,
    pub hash: Option<blake3::Hash>,
    pub text: Result<String, &'static str>,
}

fn link(meta: &Metadata) -> bool {
    #[cfg(windows)]
    {
        use std::os::windows::fs::MetadataExt;
        // Skip reparse points including directory junctions.
        meta.file_attributes() & 0x400 != 0
    }
    #[cfg(unix)]
    {
        meta.is_symlink()
    }
}

fn open(path: &Path) -> io::Result<File> {
    let mut opts = OpenOptions::new();
    opts.read(true);
    #[cfg(unix)]
    {
        use std::os::unix::fs::OpenOptionsExt;
        opts.custom_flags(libc::O_NOFOLLOW | libc::O_NONBLOCK);
    }
    #[cfg(windows)]
    {
        use std::os::windows::fs::OpenOptionsExt;
        opts.custom_flags(0x00200000); // FILE_FLAG_OPEN_REPARSE_POINT
    }
    let file = opts.open(path)?;
    let meta = file.metadata()?;
    if !meta.is_file() || link(&meta) {
        return Err(io::Error::other("not a regular file"));
    }
    Ok(file)
}

fn rules(dir: &Path) -> io::Result<Option<Gitignore>> {
    let path = dir.join(".gitignore");
    match path.symlink_metadata() {
        Err(e) if e.kind() == io::ErrorKind::NotFound => return Ok(None),
        Err(e) => return Err(e),
        Ok(meta) if link(&meta) || !meta.is_file() => return Ok(None),
        _ => {}
    }
    let mut content = String::new();
    open(&path)?
        .take(1024 * 1024 + 1)
        .read_to_string(&mut content)?;
    if content.len() > 1024 * 1024 {
        return Err(io::Error::other("oversized ignore file"));
    }
    let mut builder = GitignoreBuilder::new(dir);
    for line in content.trim_start_matches('\u{feff}').lines() {
        builder.add_line(None, line).map_err(io::Error::other)?;
    }
    builder.build().map(Some).map_err(io::Error::other)
}

impl Scope {
    pub fn scan(&self, cancelled: fn() -> bool) -> Snapshot {
        let mut entries = BTreeMap::new();
        let mut result = self.visit(cancelled, |path, entry| {
            entries.insert(path.into_os_string(), entry);
        });
        result.entries = entries;
        result
    }

    pub fn visit(
        &self,
        cancelled: fn() -> bool,
        mut accept: impl FnMut(PathBuf, Entry),
    ) -> Snapshot {
        let mut result = Snapshot::default();
        let mut budget = TEXT_BUDGET;
        let mut pending = vec![PathBuf::new()];
        let mut matchers = HashMap::new();
        while let Some(dir) = pending.pop() {
            if cancelled() {
                break;
            }
            let absolute = self.root.join(&dir);
            // A command can replace the root or any queued directory with a link.
            let list = (|| -> io::Result<_> {
                if absolute.canonicalize()? != absolute || link(&absolute.symlink_metadata()?) {
                    return Err(io::Error::other("directory changed during observation"));
                }
                if self.gitignore
                    && let Some(matcher) = rules(&absolute)?
                {
                    matchers.insert(dir.clone(), matcher);
                }
                let mut listing = fs::read_dir(&absolute)?;
                // Only the diff text budget depends on traversal order.
                let mut names = Vec::new();
                if self.mode == Mode::Diff {
                    for entry in listing.by_ref() {
                        if cancelled() {
                            return Err(io::Error::other("interrupted"));
                        }
                        names.push(entry?.file_name());
                    }
                    names.sort_unstable();
                }
                Ok(names
                    .into_iter()
                    .map(Ok)
                    .chain(listing.map(|entry| entry.map(|e| e.file_name()))))
            })();
            let Ok(names) = list else {
                result.errors += 1;
                result.skipped.insert(dir);
                continue;
            };
            for name in names {
                if cancelled() {
                    return result;
                }
                let Ok(name) = name else {
                    // Keep successful reads, but suppress inferred changes for
                    // missing entries anywhere under this partial directory.
                    result.errors += 1;
                    result.skipped.insert(dir.clone());
                    break;
                };
                if name.eq_ignore_ascii_case(".git") {
                    continue;
                }
                let full = absolute.join(&name);
                let path = if dir.as_os_str().is_empty() {
                    PathBuf::from(name)
                } else {
                    dir.join(name)
                };
                let Ok(meta) = full.symlink_metadata() else {
                    result.errors += 1;
                    result.skipped.insert(path);
                    continue;
                };
                let is_dir = meta.is_dir();
                let ignored = self.exclude.matched(&full, is_dir).is_ignore()
                    || !matchers.is_empty()
                        && dir
                            .ancestors()
                            .filter_map(|d| matchers.get(d))
                            .map(|m| m.matched(&full, is_dir))
                            .find(|m| !m.is_none())
                            .is_some_and(|m| m.is_ignore());
                if ignored || link(&meta) || (!is_dir && !meta.is_file()) {
                    result.skipped.insert(path);
                } else if is_dir {
                    pending.push(path);
                } else {
                    match capture(&full, meta, self.mode, &mut budget, cancelled) {
                        Ok(entry) => {
                            accept(path, entry);
                        }
                        Err(_) => {
                            result.errors += 1;
                            result.skipped.insert(path);
                        }
                    }
                }
            }
        }
        result
    }
}

fn capture(
    path: &Path,
    meta: Metadata,
    mode: Mode,
    budget: &mut usize,
    cancelled: fn() -> bool,
) -> io::Result<Entry> {
    let mut entry = Entry {
        size: meta.len(),
        modified: meta.modified().ok(),
        hash: None,
        text: Err("not_requested"),
    };
    if mode == Mode::Metadata {
        if entry.modified.is_none() {
            return Err(io::Error::other("missing modification time"));
        }
        return Ok(entry);
    }
    let mut file = open(path)?;
    let mut hasher = blake3::Hasher::new();
    let mut content = Vec::new();
    let retain = mode == Mode::Diff && entry.size <= TEXT_LIMIT && entry.size <= *budget as u64;
    let mut buf = [0; 32 * 1024];
    let mut remaining = entry.size;
    while remaining > 0 {
        if cancelled() {
            return Err(io::Error::other("interrupted"));
        }
        let len = remaining.min(buf.len() as u64) as usize;
        file.read_exact(&mut buf[..len])?;
        remaining -= len as u64;
        hasher.update(&buf[..len]);
        if retain {
            content.extend_from_slice(&buf[..len]);
        }
    }
    let final_meta = file.metadata()?;
    if final_meta.len() != entry.size || final_meta.modified().ok() != entry.modified {
        return Err(io::Error::other("file changed while reading"));
    }
    entry.hash = Some(hasher.finalize());
    entry.text = if entry.size > TEXT_LIMIT {
        Err("file_too_large")
    } else if !retain {
        Err("snapshot_limit")
    } else if content.contains(&0) {
        Err("binary")
    } else {
        String::from_utf8(content)
            .inspect(|text| {
                *budget -= text.len();
            })
            .map_err(|_| "binary")
    };
    Ok(entry)
}
