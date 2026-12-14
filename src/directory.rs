//! Represent a directory as a JSON object. Keep paths separate from the displayed
//! strings so a value inside an input file can never trigger filesystem access.
use std::ffi::OsStr;
use std::fs::File;
use std::io::{self, BufRead, BufReader, Read};
use std::ops::Range;
use std::os::unix::ffi::OsStrExt;
use std::path::{Path, PathBuf};
use std::rc::Rc;

use rustix::fs::{AtFlags, Dir, FileType, Mode, OFlags, openat, statat};
use serde_json::value::RawValue;

use crate::flatjson::{FlatJson, Index, Value, parse_top_level_json};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Kind {
    Directory,
    Json,
    JsonLines,
    File,
    Symlink,
    Special,
}

impl Kind {
    fn of(path: &Path, ty: FileType) -> Self {
        if ty == FileType::Directory {
            return Self::Directory;
        }
        if ty == FileType::Symlink {
            return Self::Symlink;
        }
        if ty != FileType::RegularFile {
            return Self::Special;
        }
        let ext = path.extension().unwrap_or_default();
        if ext.eq_ignore_ascii_case("json") {
            Self::Json
        } else if ext.eq_ignore_ascii_case("jsonl") || ext.eq_ignore_ascii_case("ndjson") {
            Self::JsonLines
        } else {
            Self::File
        }
    }

    fn label(self) -> &'static str {
        match self {
            Self::Directory => "<directory>",
            Self::Json => "<JSON>",
            Self::JsonLines => "<JSON Lines>",
            Self::File => "<file>",
            Self::Symlink => "<symlink>",
            Self::Special => "<special file>",
        }
    }
}

#[derive(Debug)]
pub struct Entry {
    parent: Rc<File>,
    name: PathBuf,
    kind: Kind,
}

impl Entry {
    // Resolve a single filename relative to the directory we actually listed.
    // NOFOLLOW prevents a later symlink substitution. NONBLOCK avoids hanging
    // if a file is replaced by a FIFO between listing and opening.
    fn open(&self) -> io::Result<File> {
        let mut flags = OFlags::RDONLY | OFlags::CLOEXEC | OFlags::NOFOLLOW | OFlags::NONBLOCK;
        if self.kind == Kind::Directory {
            flags |= OFlags::DIRECTORY;
        }
        Ok(openat(&*self.parent, &self.name, flags, Mode::empty())?.into())
    }
}

// In a shallow listing every child initially occupies exactly one row.
// In a recursive listing all data is embedded and there are no pending rows.
#[derive(Default)]
struct Document {
    json: String,
    pending: Vec<(usize, Entry)>,
}

impl Document {
    fn mark_pending(pending: Vec<(usize, Entry)>, data: &mut FlatJson, parent: Index) {
        for (offset, entry) in pending {
            data[parent + 1 + offset].value = Value::Deferred(Box::new(entry));
        }
    }

    fn directory(&mut self, directory: File, recursive: bool) -> io::Result<()> {
        let parent = Rc::new(directory);
        let mut entries = Vec::new();
        for item in Dir::read_from(&*parent)? {
            let item = item?;
            let name = OsStr::from_bytes(item.file_name().to_bytes());
            if name == "." || name == ".." {
                continue;
            }
            let mut ty = item.file_type();
            if ty == FileType::Unknown {
                let stat = statat(&*parent, name, AtFlags::SYMLINK_NOFOLLOW)?;
                ty = FileType::from_raw_mode(stat.st_mode);
            }
            let name = PathBuf::from(name);
            entries.push(Entry {
                parent: Rc::clone(&parent),
                kind: Kind::of(&name, ty),
                name,
            });
        }
        entries.sort_unstable_by(|a, b| {
            (a.kind != Kind::Directory, &a.name).cmp(&(b.kind != Kind::Directory, &b.name))
        });

        self.json.push('{');
        for (offset, entry) in entries.into_iter().enumerate() {
            if offset != 0 {
                self.json.push(',');
            }
            let name = entry.name.to_string_lossy();
            self.string(&name);
            self.json.push(':');
            if recursive {
                self.load(&entry, true);
            } else {
                self.string(entry.kind.label());
                if matches!(entry.kind, Kind::Directory | Kind::Json | Kind::JsonLines) {
                    self.pending.push((offset, entry));
                }
            }
        }
        self.json.push('}');
        Ok(())
    }

    fn string(&mut self, value: &str) {
        self.json.push_str(&serde_json::to_string(value).unwrap());
    }

    fn load(&mut self, entry: &Entry, recursive: bool) {
        let start = self.json.len();
        let result = match entry.kind {
            Kind::Directory => entry.open().and_then(|dir| self.directory(dir, recursive)),
            Kind::Json | Kind::JsonLines => self.file(entry),
            _ => {
                self.string(entry.kind.label());
                return;
            }
        };
        if let Err(err) = result {
            self.json.truncate(start);
            self.string(&format!("<error: {err}>"));
        }
    }

    fn file(&mut self, entry: &Entry) -> io::Result<()> {
        let mut file = entry.open()?;
        if !file.metadata()?.is_file() {
            return Err(io::Error::other("no longer a regular file"));
        }

        // Validate exactly one value before embedding it. RawValue preserves
        // key order, duplicate keys, numeric precision, and string escapes.
        if entry.kind == Kind::Json {
            let mut text = String::new();
            file.read_to_string(&mut text)?;
            self.json
                .push_str(serde_json::from_str::<&RawValue>(&text)?.get());
        } else {
            self.json.push('[');
            let mut first = true;
            for (i, line) in BufReader::new(file).split(b'\n').enumerate() {
                let line = line?;
                if line.iter().all(u8::is_ascii_whitespace) {
                    continue;
                }
                if !first {
                    self.json.push(',');
                }
                first = false;
                match serde_json::from_slice::<&RawValue>(&line) {
                    Ok(record) => self.json.push_str(record.get()),
                    Err(err) => self.string(&format!(
                        "<invalid JSON on line {}, column {}>",
                        i + 1,
                        err.column()
                    )),
                }
            }
            self.json.push(']');
        }
        Ok(())
    }
}

pub fn open(path: &Path, recursive: bool) -> Result<FlatJson, String> {
    let mut document = Document::default();
    File::open(path)
        .and_then(|dir| document.directory(dir, recursive))
        .map_err(|err| format!("{}: {err}", path.display()))?;
    let mut data = parse_top_level_json(document.json)?;
    Document::mark_pending(document.pending, &mut data, 0);
    Ok(data)
}

/// Replace a batch of placeholders in a single pass. Reuse the normal parser
/// to calculate all parent, sibling, byte and line offsets. Only the selected
/// entries touch the filesystem. Already loaded data stays in the snapshot.
pub fn expand(
    data: &mut FlatJson,
    focus: Index,
    indices: Range<Index>,
    recursive: bool,
) -> Result<Option<Index>, String> {
    let mut replacements = Vec::new();
    let mut document = Document::default();
    let mut start = 0;
    for index in indices {
        let row = &data[index];
        let Value::Deferred(entry) = &row.value else {
            continue;
        };
        if !recursive && row.parent != data[focus].parent {
            continue;
        }
        document.json.push_str(&data.1[start..row.range.start]);
        document.load(entry, recursive);
        start = row.range.end;
        replacements.push((index, std::mem::take(&mut document.pending)));
    }
    if replacements.is_empty() {
        return Ok(None);
    }
    document.json.push_str(&data.1[start..]);

    let mut updated = parse_top_level_json(document.json)?;
    let mut replacements = replacements.into_iter().peekable();
    let mut new_focus = focus;
    let mut new_index = 0;
    for (index, row) in data.0.iter_mut().enumerate() {
        if index == focus {
            new_focus = new_index;
        }

        // Previously loaded rows still correspond one-to-one. Only the
        // replacements can have gained descendants.
        if let Some((_, pending)) = replacements.next_if(|(i, _)| *i == index) {
            Document::mark_pending(pending, &mut updated, new_index);
            if let Value::OpenContainer { close_index, .. } = updated[new_index].value {
                new_index = close_index;
            }
        } else if matches!(row.value, Value::Deferred(_)) {
            std::mem::swap(&mut row.value, &mut updated[new_index].value);
        } else if row.is_opening_of_container() && row.is_collapsed() {
            updated.collapse(new_index);
        }
        new_index += 1;
    }
    debug_assert_eq!(new_index, updated.0.len());
    *data = updated;
    Ok(Some(new_focus))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::flatjson::PathType;
    use crate::search::{JumpDirection, SearchDirection, SearchState};
    use crate::viewer::{Action, JsonViewer, Mode};
    use std::fs;
    use std::os::unix::fs::symlink;
    use tempfile::tempdir;

    fn path(viewer: &JsonViewer) -> String {
        viewer
            .flatjson
            .build_path_to_node(PathType::Bracket, viewer.focused_row)
            .unwrap()
    }

    #[test]
    fn lazy_expansion_preserves_navigation_and_only_reads_once() {
        let dir = tempdir().unwrap();
        let root = dir.path();
        let file = root.join("child/config.json");
        fs::create_dir(root.join("child")).unwrap();
        fs::write(root.join("other.jsonl"), "1\n2\n").unwrap();
        let mut viewer = JsonViewer::new(open(root, false).unwrap(), Mode::Data);
        // Moving from the root to its child should not read the directory.
        assert!(!viewer.handle_action(Action::MoveRight).unwrap());
        assert_eq!(path(&viewer), r#"["child"]"#);
        fs::write(&file, "false").unwrap();
        assert!(viewer.handle_action(Action::ToggleCollapsed).unwrap());
        assert!(viewer.flatjson.1.contains("config.json"));
        fs::write(&file, r#"{"server":{"name":"mars"}}"#).unwrap();
        // A click on the new row opens the file and stays on the same key.
        assert!(viewer.handle_action(Action::Click(3)).unwrap());
        assert_eq!(path(&viewer), r#"["child"]["config.json"]"#);
        assert!(viewer.flatjson.1.contains("mars"));
        fs::write(&file, "null").unwrap();
        viewer.handle_action(Action::MoveLeft).unwrap();
        viewer.handle_action(Action::FocusParent).unwrap();
        viewer.handle_action(Action::FocusNextSibling(1)).unwrap();
        assert!(viewer.handle_action(Action::MoveRight).unwrap());
        assert_eq!(path(&viewer), r#"["other.jsonl"]"#);
        assert!(viewer.flatjson[2].is_collapsed());
        assert!(viewer.flatjson.1.contains("mars"));
        viewer.handle_action(Action::MoveRight).unwrap();
        assert_eq!(path(&viewer), r#"["other.jsonl"][0]"#);
        viewer.handle_action(Action::MoveDown(1)).unwrap();
        assert_eq!(path(&viewer), r#"["other.jsonl"][1]"#);
    }

    #[test]
    fn bulk_actions_preserve_focus_and_refresh_search_offsets() {
        let dir = tempdir().unwrap();
        let root = dir.path();
        fs::create_dir(root.join("a")).unwrap();
        fs::write(root.join("a/nested.json"), r#"{"name":"hit"}"#).unwrap();
        fs::write(root.join("b.json"), r#"{"name":"hit"}"#).unwrap();
        fs::write(root.join("c.json"), r#"["HIT","<directory>"]"#).unwrap();

        let mut viewer = JsonViewer::new(open(root, false).unwrap(), Mode::Line);
        viewer.handle_action(Action::MoveDown(3)).unwrap();
        let mut search = SearchState::initialize_search(
            "hit/s".to_owned(),
            &viewer.flatjson.1,
            SearchDirection::Forward,
        )
        .unwrap();
        assert!(!search.any_matches());

        assert!(viewer.handle_action(Action::ExpandNodeAndSiblings).unwrap());
        assert_eq!(path(&viewer), r#"["c.json"]"#);
        assert!(matches!(viewer.flatjson[2].value, Value::Deferred(_)));
        search.refresh(&viewer.flatjson.1);
        assert_eq!(search.num_matches(), 1);

        assert!(
            viewer
                .handle_action(Action::DeepExpandNodeAndSiblings)
                .unwrap()
        );
        assert_eq!(path(&viewer), r#"["c.json"]"#);
        assert_eq!(viewer.flatjson.1, open(root, true).unwrap().1);
        search.refresh(&viewer.flatjson.1);
        assert_eq!(search.num_matches(), 2);
        let hit = search.jump_to_match(0, &viewer.flatjson, JumpDirection::Next, 1);
        assert_eq!(
            viewer
                .flatjson
                .build_path_to_node(PathType::Bracket, hit)
                .unwrap(),
            r#"["a"]["nested.json"]["name"]"#
        );
        // Text matching a placeholder in real data is inert.
        assert!(
            !viewer
                .handle_action(Action::DeepExpandNodeAndSiblings)
                .unwrap()
        );
    }

    #[test]
    fn replacing_directories_does_not_redirect_pending_entries() {
        let root = tempdir().unwrap();
        let external = tempdir().unwrap();
        fs::write(external.path().join("data.json"), "42").unwrap();
        let first = root.path().join("a");
        let second = root.path().join("b");
        fs::create_dir(&first).unwrap();
        fs::create_dir(&second).unwrap();
        fs::write(first.join("data.json"), "123").unwrap();
        let mut viewer = JsonViewer::new(open(root.path(), false).unwrap(), Mode::Data);
        viewer.handle_action(Action::MoveRight).unwrap();
        viewer.handle_action(Action::MoveRight).unwrap();

        // One directory has been listed. The other is still unopened.
        for path in [&first, &second] {
            fs::rename(path, path.with_extension("old")).unwrap();
            symlink(external.path(), path).unwrap();
        }
        viewer
            .handle_action(Action::DeepExpandNodeAndSiblings)
            .unwrap();
        assert!(viewer.flatjson.1.contains("123"));
        assert!(!viewer.flatjson.1.contains("42"));
        assert!(viewer.flatjson.1.contains("<error:"));
    }

    #[test]
    fn removed_and_replaced_files_are_local_errors() {
        let dir = tempdir().unwrap();
        let file = dir.path().join("changed.json");
        let other = dir.path().join("removed.json");
        fs::write(&file, "null").unwrap();
        fs::write(&other, "true").unwrap();
        let mut viewer = JsonViewer::new(open(dir.path(), false).unwrap(), Mode::Data);
        fs::remove_file(&file).unwrap();
        fs::remove_file(&other).unwrap();
        fs::write(dir.path().join("secret"), "42").unwrap();
        symlink("secret", &file).unwrap();
        assert!(
            viewer
                .handle_action(Action::DeepExpandNodeAndSiblings)
                .unwrap()
        );
        assert_eq!(viewer.flatjson.1.matches("<error:").count(), 2);
        assert!(!viewer.flatjson.1.contains("42"));
    }
}
