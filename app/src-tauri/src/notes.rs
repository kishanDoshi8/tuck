//! Note files on disk (docs/SPEC.md, "Notes"; ADR 0005): plain Markdown
//! files in the notes folder, outside the vault and not encrypted. The rules
//! that need no file system (names, titles, line endings) are in
//! `tuck_core::notes`. Note text is never logged: errors name the file only.

use std::fs;
use std::io::{self, Write};
use std::path::{Path, PathBuf};
use std::time::{SystemTime, UNIX_EPOCH};

use serde::{Deserialize, Serialize};
use tuck_core::notes::{
    self as rules, ATTACHMENTS_FOLDER, EDITABLE_BYTES, IMAGE_BYTES, READABLE_BYTES,
};

use crate::error::{CommandError, CommandResult, ErrorCode};

/// Where deleted notes go, inside the notes folder.
const DELETED_FOLDER: &str = "deleted";

/// What a note file looked like when tuck last read or wrote it, to notice
/// another program changing it in the meantime.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Stamp {
    /// Microseconds since 1970: exact enough, and still a safe JavaScript number.
    modified_us: u64,
    len: u64,
}

/// How the file stores text the editor does not show, kept when saving.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct FileFormat {
    /// Windows line endings (CRLF).
    crlf: bool,
    /// A UTF-8 byte order mark, as older Notepad writes.
    bom: bool,
}

/// A note as the editor gets it.
#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct NoteContent {
    name: String,
    /// `None` when the file cannot be shown; `problem` says why.
    text: Option<String>,
    format: FileFormat,
    stamp: Stamp,
    /// Too large to edit in tuck (over `EDITABLE_BYTES`).
    read_only: bool,
    problem: Option<String>,
}

/// The result of saving a note.
#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct WriteOutcome {
    /// The note's file name; `None` for a new note that was still empty.
    name: Option<String>,
    stamp: Option<Stamp>,
    /// When another program had changed the file: the name its version was
    /// kept under.
    kept_other: Option<String>,
}

impl WriteOutcome {
    /// The note's file name; `None` for a new note that was still empty.
    pub fn name(&self) -> Option<&str> {
        self.name.as_deref()
    }
}

/// The most recently edited note in `dir` that is not in `skip`, if there
/// is one. The popup skips notes open in a window: they are edited there.
///
/// # Errors
/// When the folder exists but cannot be read.
pub fn latest(dir: &Path, skip: &[String]) -> CommandResult<Option<String>> {
    let newest = note_files(dir)?
        .into_iter()
        .filter(|(name, _)| !skip.contains(name))
        .max_by_key(|(_, meta)| meta.modified().unwrap_or(UNIX_EPOCH));
    Ok(newest.map(|(name, _)| name))
}

/// A note in the list.
#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct NoteSummary {
    name: String,
    /// Empty for a note without text, or one tuck cannot read.
    title: String,
    /// A line of the note under the title (see `tuck_core::notes::snippet`).
    snippet: String,
    /// Milliseconds since 1970, for "2 hours ago".
    modified_ms: u64,
    /// Open in its own window, so the popup does not edit it.
    in_window: bool,
}

/// The notes in `dir` that match `filter` (see `tuck_core::notes::match_note`),
/// title matches first, then most recently edited first. A note tuck cannot
/// read as text is matched by its file name only.
///
/// # Errors
/// When the folder exists but cannot be read.
pub fn list(dir: &Path, filter: &str, in_window: &[String]) -> CommandResult<Vec<NoteSummary>> {
    let mut found = Vec::new();
    for (name, meta) in note_files(dir)? {
        let text = if meta.len() <= READABLE_BYTES {
            fs::read(dir.join(&name))
                .ok()
                .and_then(|bytes| String::from_utf8(bytes).ok())
        } else {
            None
        };
        let text = text.map(|text| rules::to_editor_text(&text).0);
        let title = text.as_deref().map(rules::title).unwrap_or_default();
        let matched = match &text {
            Some(text) => rules::match_note(&title, text, filter),
            None => rules::match_note(&name, "", filter),
        };
        let Some(matched) = matched else {
            continue;
        };
        let snippet = text
            .as_deref()
            .map(|text| rules::snippet(text, filter))
            .unwrap_or_default();
        let modified_ms = meta
            .modified()
            .ok()
            .and_then(|time| time.duration_since(UNIX_EPOCH).ok())
            .map_or(0, |d| u64::try_from(d.as_millis()).unwrap_or(u64::MAX));
        found.push((
            matched,
            NoteSummary {
                in_window: in_window.contains(&name),
                name,
                title,
                snippet,
                modified_ms,
            },
        ));
    }
    found.sort_by(|(a_match, a), (b_match, b)| {
        a_match
            .cmp(b_match)
            .then(b.modified_ms.cmp(&a.modified_ms))
            .then_with(|| a.name.cmp(&b.name))
    });
    Ok(found.into_iter().map(|(_, summary)| summary).collect())
}

/// Moves the note `name` to the `deleted` folder inside `dir`, which tuck
/// never empties, so a deleted note can still be found (docs/SPEC.md,
/// "Notes", Delete). Returns the name it has there.
///
/// # Errors
/// `InvalidInput` for a bad name, `NotFound` when the note is gone,
/// `Internal` when it cannot be moved.
pub fn delete(dir: &Path, name: &str) -> CommandResult<String> {
    let from = note_path(dir, name)?;
    if !from.is_file() {
        return Err(CommandError::new(
            ErrorCode::NotFound,
            format!("{name} is no longer in the notes folder"),
        ));
    }
    // Its images, read before the note moves (see below).
    let images = fs::read(&from)
        .ok()
        .and_then(|bytes| String::from_utf8(bytes).ok())
        .map(|text| rules::image_refs(&text))
        .unwrap_or_default();
    let deleted = dir.join(DELETED_FOLDER);
    fs::create_dir_all(&deleted).map_err(|e| io_error("cannot create", &deleted, &e))?;
    let target = first_free(&deleted, |n| rules::numbered(name, n));
    fs::rename(&from, deleted.join(&target)).map_err(|e| io_error("cannot delete", &from, &e))?;
    move_unused_images(dir, &images);
    Ok(target)
}

/// Moves the images of a deleted note that no other note mentions to
/// `deleted/attachments`, next to the note, so the attachments folder does
/// not keep pictures nothing shows. Best effort: the note is deleted
/// already, and an image left behind is harmless.
fn move_unused_images(dir: &Path, images: &[String]) {
    if images.is_empty() {
        return;
    }
    let Ok(notes) = note_files(dir) else {
        return;
    };
    let mut used: Vec<String> = Vec::new();
    for (name, meta) in notes {
        if meta.len() > READABLE_BYTES {
            // Not read, so its images count as used.
            return;
        }
        if let Some(text) = fs::read(dir.join(&name))
            .ok()
            .and_then(|b| String::from_utf8(b).ok())
        {
            used.extend(rules::image_refs(&text));
        }
    }
    let from_dir = dir.join(ATTACHMENTS_FOLDER);
    let to_dir = dir.join(DELETED_FOLDER).join(ATTACHMENTS_FOLDER);
    for image in images.iter().filter(|image| !used.contains(image)) {
        let from = from_dir.join(image);
        if !from.is_file() || fs::create_dir_all(&to_dir).is_err() {
            continue;
        }
        let target = first_free(&to_dir, |n| numbered_image(image, n));
        let _ = fs::rename(&from, to_dir.join(target));
    }
}

/// `name`, or with `-n` before its extension from 2 on (`a-2.png`).
fn numbered_image(name: &str, n: u32) -> String {
    match (n, name.rsplit_once('.')) {
        (0 | 1, _) | (_, None) => name.to_string(),
        (_, Some((stem, extension))) => format!("{stem}-{n}.{extension}"),
    }
}

/// Saves a pasted image in the attachments folder (ADR 0014) and returns
/// its file name there. The bytes must be a PNG, JPEG, GIF or WebP image of
/// at most `IMAGE_BYTES`; the name is tuck's own, from the time.
///
/// # Errors
/// `InvalidInput` for anything else, `Internal` when it cannot be written.
pub fn save_image(
    dir: &Path,
    bytes: &[u8],
    now: SystemTime,
    utc_offset_seconds: i32,
) -> CommandResult<String> {
    if bytes.len() > IMAGE_BYTES {
        return Err(CommandError::new(
            ErrorCode::InvalidInput,
            format!(
                "the image is larger than {} MB",
                IMAGE_BYTES / (1024 * 1024)
            ),
        ));
    }
    let extension = rules::image_extension(bytes).ok_or_else(|| {
        CommandError::new(
            ErrorCode::InvalidInput,
            "only PNG, JPEG, GIF and WebP images can be pasted",
        )
    })?;
    let folder = dir.join(ATTACHMENTS_FOLDER);
    fs::create_dir_all(&folder).map_err(|e| io_error("cannot create", &folder, &e))?;
    let seconds = now
        .duration_since(UNIX_EPOCH)
        .map_or(0, |d| i64::try_from(d.as_secs()).unwrap_or(i64::MAX));
    let name = first_free(&folder, |n| {
        rules::image_name(seconds, utc_offset_seconds, extension, n)
    });
    let path = folder.join(&name);
    write_replacing(&path, bytes).map_err(|e| io_error("cannot save", &path, &e))?;
    Ok(name)
}

/// The path of image `name` in the attachments folder, refusing names that
/// could leave it.
///
/// # Errors
/// `InvalidInput` for a bad name, `NotFound` when there is no such image.
pub fn image_path(dir: &Path, name: &str) -> CommandResult<PathBuf> {
    if !rules::is_image_name(name) {
        return Err(CommandError::new(
            ErrorCode::InvalidInput,
            format!("{name:?} is not an image file name"),
        ));
    }
    let path = dir.join(ATTACHMENTS_FOLDER).join(name);
    if !path.is_file() {
        return Err(CommandError::new(
            ErrorCode::NotFound,
            format!("{name} is not in the attachments folder"),
        ));
    }
    Ok(path)
}

/// The bytes of image `name`, to show in a note. Only images tuck can show
/// (by their bytes) and of at most `IMAGE_BYTES` are read.
///
/// # Errors
/// `InvalidInput` for a bad name, a file too large or not an image,
/// `NotFound` when it is gone, `Internal` when it cannot be read.
pub fn read_image(dir: &Path, name: &str) -> CommandResult<Vec<u8>> {
    let path = image_path(dir, name)?;
    let meta = fs::metadata(&path).map_err(|e| io_error("cannot read", &path, &e))?;
    if meta.len() > IMAGE_BYTES as u64 {
        return Err(CommandError::new(
            ErrorCode::InvalidInput,
            format!("{name} is larger than {} MB", IMAGE_BYTES / (1024 * 1024)),
        ));
    }
    let bytes = fs::read(&path).map_err(|e| io_error("cannot read", &path, &e))?;
    if rules::image_extension(&bytes).is_none() {
        return Err(CommandError::new(
            ErrorCode::InvalidInput,
            format!("{name} is not an image tuck can show"),
        ));
    }
    Ok(bytes)
}

/// The note files directly in `dir` (not in `deleted`), with their metadata.
/// A missing folder has none: it is created at the first save.
fn note_files(dir: &Path) -> CommandResult<Vec<(String, fs::Metadata)>> {
    let entries = match fs::read_dir(dir) {
        Ok(entries) => entries,
        Err(error) if error.kind() == io::ErrorKind::NotFound => return Ok(Vec::new()),
        Err(error) => return Err(io_error("cannot read the notes folder", dir, &error)),
    };
    let mut files = Vec::new();
    for entry in entries.flatten() {
        let Ok(name) = entry.file_name().into_string() else {
            continue;
        };
        let Ok(meta) = entry.metadata() else {
            continue;
        };
        if meta.is_file() && rules::is_note_name(&name) {
            files.push((name, meta));
        }
    }
    Ok(files)
}

/// Reads the note `name` in `dir`.
///
/// # Errors
/// `InvalidInput` for a name that is not a note file name, `NotFound` when
/// the file is gone, `Internal` when it cannot be read.
pub fn read(dir: &Path, name: &str) -> CommandResult<NoteContent> {
    let path = note_path(dir, name)?;
    let meta = fs::metadata(&path).map_err(|e| io_error("cannot open", &path, &e))?;
    let stamp = stamp_of(&meta);
    let mut content = NoteContent {
        name: name.to_string(),
        text: None,
        format: FileFormat::default(),
        stamp,
        read_only: meta.len() > EDITABLE_BYTES,
        problem: None,
    };
    if meta.len() > READABLE_BYTES {
        content.problem = Some(format!(
            "{name} is too large to open in tuck. Open it in another editor."
        ));
        return Ok(content);
    }
    let bytes = fs::read(&path).map_err(|e| io_error("cannot open", &path, &e))?;
    let Ok(text) = String::from_utf8(bytes) else {
        content.problem = Some(format!(
            "{name} is not UTF-8 text, so tuck cannot show it. Open it in another editor."
        ));
        return Ok(content);
    };
    let (text, bom) = match text.strip_prefix('\u{feff}') {
        Some(rest) => (rest.to_string(), true),
        None => (text, false),
    };
    let (text, crlf) = rules::to_editor_text(&text);
    content.text = Some(text);
    content.format = FileFormat { crlf, bom };
    Ok(content)
}

/// Saves `text` as the note `name` in `dir`, or as a new note when `name`
/// is `None` (named from `now` in local time; nothing is written while it
/// is empty). `expected` is the stamp from when the editor read or last
/// saved the note: if the file changed since, the other version is kept
/// under a "(changed elsewhere)" name and `text` is saved as the note.
///
/// # Errors
/// `InvalidInput` for a bad name or a note too large to edit, `Internal`
/// when the folder or file cannot be written.
pub fn write(
    dir: &Path,
    name: Option<&str>,
    text: &str,
    format: FileFormat,
    expected: Option<Stamp>,
    now: SystemTime,
    utc_offset_seconds: i32,
) -> CommandResult<WriteOutcome> {
    let mut file_text = rules::to_file_text(text, format.crlf);
    if format.bom {
        file_text.insert(0, '\u{feff}');
    }
    if file_text.len() as u64 > EDITABLE_BYTES {
        return Err(CommandError::new(
            ErrorCode::InvalidInput,
            "this note is too large to save in tuck (1 MB); open it in another editor",
        ));
    }
    let mut kept_other = None;
    let name = match name {
        Some(name) => {
            let path = note_path(dir, name)?;
            if let (Some(expected), Ok(meta)) = (expected, fs::metadata(&path))
                && stamp_of(&meta) != expected
            {
                kept_other = Some(keep_other_version(dir, name)?);
            }
            name.to_string()
        }
        None if text.trim().is_empty() => {
            return Ok(WriteOutcome {
                name: None,
                stamp: None,
                kept_other: None,
            });
        }
        None => {
            fs::create_dir_all(dir)
                .map_err(|e| io_error("cannot create the notes folder", dir, &e))?;
            new_name(dir, now, utc_offset_seconds)
        }
    };
    let path = dir.join(&name);
    write_replacing(&path, file_text.as_bytes()).map_err(|e| io_error("cannot save", &path, &e))?;
    let stamp = fs::metadata(&path)
        .map(|meta| stamp_of(&meta))
        .map_err(|e| io_error("cannot check", &path, &e))?;
    Ok(WriteOutcome {
        name: Some(name),
        stamp: Some(stamp),
        kept_other,
    })
}

/// Whether `dir` is inside a OneDrive folder, which uploads notes as they
/// are (they are not encrypted). OneDrive sets these variables for the
/// signed-in user. Windows paths ignore case, so a typed `c:\users\...`
/// counts too.
pub fn is_in_onedrive(dir: &Path) -> bool {
    let dir = lowercase(dir);
    ["OneDrive", "OneDriveConsumer", "OneDriveCommercial"]
        .iter()
        .filter_map(std::env::var_os)
        .map(|root| lowercase(Path::new(&root)))
        .any(|root| !root.as_os_str().is_empty() && dir.starts_with(root))
}

fn lowercase(path: &Path) -> PathBuf {
    PathBuf::from(path.to_string_lossy().to_lowercase())
}

/// The path of note `name`, refusing names that could leave the folder.
fn note_path(dir: &Path, name: &str) -> CommandResult<PathBuf> {
    if rules::is_note_name(name) {
        Ok(dir.join(name))
    } else {
        Err(CommandError::new(
            ErrorCode::InvalidInput,
            format!("{name:?} is not a note file name"),
        ))
    }
}

/// A file name for a new note that no file has yet.
fn new_name(dir: &Path, now: SystemTime, utc_offset_seconds: i32) -> String {
    let seconds = now
        .duration_since(UNIX_EPOCH)
        .map_or(0, |d| i64::try_from(d.as_secs()).unwrap_or(i64::MAX));
    let base = rules::file_name(seconds, utc_offset_seconds);
    first_free(dir, |n| rules::numbered(&base, n))
}

/// The first of `name(1)`, `name(2)`, ... that no file in `dir` has.
fn first_free(dir: &Path, name: impl Fn(u32) -> String) -> String {
    let mut n = 1;
    loop {
        let candidate = name(n);
        if !dir.join(&candidate).exists() {
            return candidate;
        }
        n += 1;
    }
}

/// Moves the file another program changed to a "(changed elsewhere)" name,
/// so neither version is lost. Returns that name.
fn keep_other_version(dir: &Path, name: &str) -> CommandResult<String> {
    let other = first_free(dir, |n| rules::changed_elsewhere_name(name, n));
    let from = dir.join(name);
    fs::rename(&from, dir.join(&other)).map_err(|e| io_error("cannot keep", &from, &e))?;
    Ok(other)
}

/// Writes `bytes` to a temporary file next to `path` and renames it over
/// `path`, so a crash or full disk cannot leave half a note.
fn write_replacing(path: &Path, bytes: &[u8]) -> io::Result<()> {
    let file_name = path
        .file_name()
        .map(|name| name.to_string_lossy().into_owned())
        .unwrap_or_default();
    let temp = path.with_file_name(format!(".{file_name}.tuck-saving"));
    let result = (|| {
        let mut file = fs::File::create(&temp)?;
        file.write_all(bytes)?;
        file.sync_all()?;
        drop(file);
        fs::rename(&temp, path)
    })();
    if result.is_err() {
        let _ = fs::remove_file(&temp);
    }
    result
}

fn stamp_of(meta: &fs::Metadata) -> Stamp {
    let modified_us = meta
        .modified()
        .ok()
        .and_then(|time| time.duration_since(UNIX_EPOCH).ok())
        .map_or(0, |d| u64::try_from(d.as_micros()).unwrap_or(u64::MAX));
    Stamp {
        modified_us,
        len: meta.len(),
    }
}

fn io_error(action: &str, path: &Path, error: &io::Error) -> CommandError {
    let code = if error.kind() == io::ErrorKind::NotFound {
        ErrorCode::NotFound
    } else {
        ErrorCode::Internal
    };
    CommandError::new(code, format!("{action} {}: {error}", path.display()))
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::time::Duration;

    /// 2026-12-08 14:32:05 UTC.
    fn now() -> SystemTime {
        UNIX_EPOCH + Duration::from_secs(1_796_740_325)
    }

    fn temp_dir(name: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!("tuck-notes-{name}-{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        dir
    }

    fn save_new(dir: &Path, text: &str) -> WriteOutcome {
        write(dir, None, text, FileFormat::default(), None, now(), 0).unwrap()
    }

    #[test]
    fn a_new_note_is_written_only_once_it_has_text() {
        let dir = temp_dir("new");
        let empty = save_new(&dir, "  \n");
        assert!(empty.name.is_none());
        assert!(!dir.exists(), "no folder for an empty note");

        let first = save_new(&dir, "deploy plan");
        assert_eq!(first.name.as_deref(), Some("2026-12-08-143205.md"));
        let second = save_new(&dir, "another");
        assert_eq!(second.name.as_deref(), Some("2026-12-08-143205 2.md"));
        assert!(latest(&dir, &[]).unwrap().is_some());
        // Notes open in a window are skipped by the popup and marked in the list.
        let in_window = [String::from("2026-12-08-143205 2.md")];
        assert_eq!(
            latest(&dir, &in_window).unwrap().as_deref(),
            Some("2026-12-08-143205.md")
        );
        let listed = list(&dir, "", &in_window).unwrap();
        assert!(
            listed
                .iter()
                .any(|note| note.in_window && note.name == in_window[0])
        );
        assert!(
            listed
                .iter()
                .any(|note| !note.in_window && note.name != in_window[0])
        );
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn saving_keeps_the_file_format() {
        let dir = temp_dir("format");
        fs::create_dir_all(&dir).unwrap();
        fs::write(dir.join("hosts.md"), "\u{feff}one\r\ntwo\r\n").unwrap();
        let note = read(&dir, "hosts.md").unwrap();
        assert_eq!(note.text.as_deref(), Some("one\ntwo\n"));
        assert_eq!(
            note.format,
            FileFormat {
                crlf: true,
                bom: true
            }
        );

        write(
            &dir,
            Some("hosts.md"),
            "one\ntwo\nthree\n",
            note.format,
            Some(note.stamp),
            now(),
            0,
        )
        .unwrap();
        let bytes = fs::read(dir.join("hosts.md")).unwrap();
        assert_eq!(bytes, "\u{feff}one\r\ntwo\r\nthree\r\n".as_bytes());
        let leftovers: Vec<_> = fs::read_dir(&dir).unwrap().flatten().collect();
        assert_eq!(leftovers.len(), 1, "no temporary file left behind");
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn a_change_made_elsewhere_is_kept_next_to_the_note() {
        let dir = temp_dir("conflict");
        let saved = save_new(&dir, "tuck's text");
        let name = saved.name.unwrap();
        fs::write(dir.join(&name), "edited in another editor, longer").unwrap();

        let outcome = write(
            &dir,
            Some(&name),
            "tuck's text, more",
            FileFormat::default(),
            saved.stamp,
            now(),
            0,
        )
        .unwrap();
        let other = outcome.kept_other.unwrap();
        assert_eq!(other, "2026-12-08-143205 (changed elsewhere).md");
        assert_eq!(
            fs::read_to_string(dir.join(&name)).unwrap(),
            "tuck's text, more"
        );
        assert_eq!(
            fs::read_to_string(dir.join(&other)).unwrap(),
            "edited in another editor, longer"
        );

        // Saving again with the new stamp is not a conflict.
        let again = write(
            &dir,
            Some(&name),
            "x",
            FileFormat::default(),
            outcome.stamp,
            now(),
            0,
        )
        .unwrap();
        assert!(again.kept_other.is_none());
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn the_list_filters_and_sorts_title_matches_first() {
        let dir = temp_dir("list");
        fs::create_dir_all(&dir).unwrap();
        fs::write(dir.join("a.md"), "Deploy plan\nrestart nginx").unwrap();
        fs::write(dir.join("b.md"), "Hosts\nnginx on 203.0.113.7").unwrap();
        fs::write(dir.join("c.md"), "Nginx tuning\nworkers").unwrap();
        fs::write(dir.join("binary.md"), [0xff, 0xfe]).unwrap();
        fs::write(dir.join("ignored.txt"), "nginx").unwrap();

        let all = list(&dir, "", &[]).unwrap();
        assert_eq!(all.len(), 4);
        let names = |filter: &str| -> Vec<String> {
            list(&dir, filter, &[])
                .unwrap()
                .into_iter()
                .map(|n| n.name)
                .collect()
        };
        let nginx = names("NGINX");
        assert_eq!(nginx[0], "c.md", "title match first");
        assert_eq!(nginx.len(), 3);
        assert_eq!(names("binary"), ["binary.md"]);
        let hosts = &list(&dir, "203.0", &[]).unwrap()[0];
        assert_eq!(
            (hosts.title.as_str(), hosts.snippet.as_str()),
            ("Hosts", "nginx on 203.0.113.7")
        );
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn delete_moves_the_note_to_the_deleted_folder() {
        let dir = temp_dir("delete");
        fs::create_dir_all(&dir).unwrap();
        fs::write(dir.join("old.md"), "first").unwrap();
        assert_eq!(delete(&dir, "old.md").unwrap(), "old.md");
        fs::write(dir.join("old.md"), "second").unwrap();
        assert_eq!(delete(&dir, "old.md").unwrap(), "old 2.md");
        assert_eq!(
            fs::read_to_string(dir.join("deleted").join("old 2.md")).unwrap(),
            "second"
        );
        assert!(
            list(&dir, "", &[]).unwrap().is_empty(),
            "deleted notes are not listed"
        );
        assert!(latest(&dir, &[]).unwrap().is_none());
        assert_eq!(
            delete(&dir, "old.md").unwrap_err().code,
            ErrorCode::NotFound
        );
        assert_eq!(
            delete(&dir, "../old.md").unwrap_err().code,
            ErrorCode::InvalidInput
        );
        let _ = fs::remove_dir_all(&dir);
    }

    const PNG: &[u8] = b"\x89PNG\r\n\x1a\nfake image data";

    #[test]
    fn pasted_images_are_saved_in_the_attachments_folder() {
        let dir = temp_dir("images");
        let first = save_image(&dir, PNG, now(), 0).unwrap();
        let second = save_image(&dir, PNG, now(), 0).unwrap();
        assert_eq!(first, "2026-12-08-143205.png");
        assert_eq!(second, "2026-12-08-143205-2.png");
        assert_eq!(read_image(&dir, &first).unwrap(), PNG);
        // Not an image, too large, or a name that leaves the folder.
        assert_eq!(
            save_image(&dir, b"MZ not an image", now(), 0)
                .unwrap_err()
                .code,
            ErrorCode::InvalidInput
        );
        let large = [PNG, &vec![0; IMAGE_BYTES]].concat();
        assert_eq!(
            save_image(&dir, &large, now(), 0).unwrap_err().code,
            ErrorCode::InvalidInput
        );
        assert_eq!(
            read_image(&dir, "../a.png").unwrap_err().code,
            ErrorCode::InvalidInput
        );
        assert_eq!(
            read_image(&dir, "missing.png").unwrap_err().code,
            ErrorCode::NotFound
        );
        // A file put there by hand that is not an image is not shown.
        fs::write(dir.join(ATTACHMENTS_FOLDER).join("fake.png"), b"text").unwrap();
        assert_eq!(
            read_image(&dir, "fake.png").unwrap_err().code,
            ErrorCode::InvalidInput
        );
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn deleting_a_note_moves_only_its_unused_images() {
        let dir = temp_dir("delete-images");
        let mine = save_image(&dir, PNG, now(), 0).unwrap();
        let shared = save_image(&dir, PNG, now(), 0).unwrap();
        let note = save_new(
            &dir,
            &format!("# A\n![](attachments/{mine})\n![](attachments/{shared})"),
        );
        let other_name = format!("other{}", rules::EXTENSION);
        fs::write(
            dir.join(&other_name),
            format!("# B\nsee ![](attachments/{shared})"),
        )
        .unwrap();
        delete(&dir, note.name().unwrap()).unwrap();
        let attachments = dir.join(ATTACHMENTS_FOLDER);
        assert!(!attachments.join(&mine).exists());
        assert!(
            dir.join(DELETED_FOLDER)
                .join(ATTACHMENTS_FOLDER)
                .join(&mine)
                .is_file()
        );
        assert!(
            attachments.join(&shared).is_file(),
            "another note still shows it"
        );
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn names_outside_the_folder_are_refused() {
        let dir = temp_dir("names");
        for name in ["../config.json", "..\\vault.md", "sub/x.md"] {
            assert_eq!(read(&dir, name).unwrap_err().code, ErrorCode::InvalidInput);
            let error = write(&dir, Some(name), "x", FileFormat::default(), None, now(), 0);
            assert_eq!(error.unwrap_err().code, ErrorCode::InvalidInput);
        }
    }

    #[test]
    fn large_and_non_text_files_are_not_edited() {
        let dir = temp_dir("large");
        fs::create_dir_all(&dir).unwrap();
        fs::write(
            dir.join("big.md"),
            "a".repeat(usize::try_from(EDITABLE_BYTES).unwrap() + 1),
        )
        .unwrap();
        let big = read(&dir, "big.md").unwrap();
        assert!(big.read_only && big.text.is_some());
        let error = write(
            &dir,
            Some("big.md"),
            &"a".repeat(2 << 20),
            FileFormat::default(),
            None,
            now(),
            0,
        );
        assert_eq!(error.unwrap_err().code, ErrorCode::InvalidInput);

        fs::write(dir.join("binary.md"), [0xff, 0xfe, 0x00]).unwrap();
        let binary = read(&dir, "binary.md").unwrap();
        assert!(binary.text.is_none() && binary.problem.is_some());
        assert_eq!(read(&dir, "gone.md").unwrap_err().code, ErrorCode::NotFound);
        let _ = fs::remove_dir_all(&dir);
    }
}
