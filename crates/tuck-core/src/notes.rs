//! Notes (docs/SPEC.md, "Notes"): plain Markdown files kept outside the
//! vault. This module holds the rules that need no file system: note file
//! names, titles, line endings, the list filter, the check for secrets
//! pasted into a note, and the rules for images pasted into notes. Reading and writing the
//! files is the app's job.

use crate::abbrev::Abbreviations;
use crate::detect::{ValueKind, detect};
use crate::parse::civil_from_days;

/// The extension of note files.
pub const EXTENSION: &str = ".md";

/// Notes larger than this open read-only, so the text field stays quick.
pub const EDITABLE_BYTES: u64 = 1024 * 1024;

/// Notes larger than this are not opened at all; another editor suits them.
pub const READABLE_BYTES: u64 = 8 * 1024 * 1024;

/// Longest title shown, in characters.
const TITLE_CHARS: usize = 80;

/// Longest note file name accepted, in bytes. Windows allows 255 characters.
const NAME_BYTES: usize = 200;

/// The file name of a note created at `unix_seconds`, in local time
/// (`utc_offset_seconds` east of UTC): `2026-12-08-143205.md`. Fixed at
/// creation, so it never changes while typing and names sort by date.
pub fn file_name(unix_seconds: i64, utc_offset_seconds: i32) -> String {
    let local = unix_seconds + i64::from(utc_offset_seconds);
    let days = local.div_euclid(86_400);
    let second_of_day = local.rem_euclid(86_400);
    // Outside years 0 to 65535 only with a broken clock; any fixed name will do.
    let Some(date) = civil_from_days(days) else {
        return format!("note{EXTENSION}");
    };
    format!(
        "{:04}-{:02}-{:02}-{:02}{:02}{:02}{EXTENSION}",
        date.year,
        date.month,
        date.day,
        second_of_day / 3600,
        second_of_day % 3600 / 60,
        second_of_day % 60,
    )
}

/// `name` with ` 2`, ` 3`, ... before the extension, for a name already
/// taken: `2026-12-08-143205 2.md`. `n` below 2 leaves it as it is.
pub fn numbered(name: &str, n: u32) -> String {
    if n < 2 {
        return name.to_string();
    }
    format!("{} {n}{EXTENSION}", stem(name))
}

/// The name for the version of `name` that another program wrote while tuck
/// had the note open: `<stem> (changed elsewhere).md`, numbered from 2.
pub fn changed_elsewhere_name(name: &str, n: u32) -> String {
    let suffix = if n < 2 {
        String::new()
    } else {
        format!(" {n}")
    };
    format!("{} (changed elsewhere{suffix}){EXTENSION}", stem(name))
}

/// Whether `name` is a plain note file name: ends in `.md`, has no folder
/// part, and is a name Windows accepts. Names come from the frontend, so
/// this keeps every note operation inside the notes folder.
pub fn is_note_name(name: &str) -> bool {
    let Some(stem) = name.strip_suffix(EXTENSION) else {
        return false;
    };
    !stem.trim().is_empty()
        && name.len() <= NAME_BYTES
        && !name.starts_with('.')
        && !stem.ends_with(['.', ' '])
        && !name.chars().any(|c| {
            c.is_control() || matches!(c, '/' | '\\' | ':' | '*' | '?' | '"' | '<' | '>' | '|')
        })
}

/// The note's title: its first line with text, without Markdown heading
/// marks, shortened. Image lines are skipped. Empty for a note without text.
pub fn title(text: &str) -> String {
    let line = text
        .lines()
        .map(str::trim)
        .find(|line| !line.is_empty() && image_line(line).is_none());
    let line = line.unwrap_or("").trim_start_matches('#').trim();
    line.chars().take(TITLE_CHARS).collect()
}

/// The folder inside the notes folder where pasted images are kept (ADR
/// 0014). Notes refer to them as `![](attachments/NAME)`.
pub const ATTACHMENTS_FOLDER: &str = "attachments";

/// The largest image a note takes or shows, in bytes.
pub const IMAGE_BYTES: usize = 10 * 1024 * 1024;

/// The image types notes show, by file extension.
const IMAGE_EXTENSIONS: [&str; 4] = ["png", "jpg", "gif", "webp"];

/// The file extension for an image, from its first bytes: `png`, `jpg`,
/// `gif` or `webp`, or `None` for anything else. The bytes decide, not a
/// name or a type the clipboard claims, so nothing else is saved as an image.
pub fn image_extension(bytes: &[u8]) -> Option<&'static str> {
    if bytes.starts_with(b"\x89PNG\r\n\x1a\n") {
        Some("png")
    } else if bytes.starts_with(&[0xFF, 0xD8, 0xFF]) {
        Some("jpg")
    } else if bytes.starts_with(b"GIF87a") || bytes.starts_with(b"GIF89a") {
        Some("gif")
    } else if bytes.len() >= 12 && bytes.starts_with(b"RIFF") && &bytes[8..12] == b"WEBP" {
        Some("webp")
    } else {
        None
    }
}

/// The file name for an image pasted at `unix_seconds`, in local time, like
/// a note's: `2026-12-31-143205.png`; the `n`th (from 2) with a number,
/// `2026-12-31-143205-2.png`. No spaces, so the Markdown needs no escaping.
pub fn image_name(unix_seconds: i64, utc_offset_seconds: i32, extension: &str, n: u32) -> String {
    let note = file_name(unix_seconds, utc_offset_seconds);
    let base = stem(&note);
    if n < 2 {
        format!("{base}.{extension}")
    } else {
        format!("{base}-{n}.{extension}")
    }
}

/// Whether `name` is an image file name notes can refer to: ASCII letters,
/// digits, `-`, `_` and `.`, one of the image extensions in lower case, and
/// nothing that could leave the attachments folder (no separators, no `..`,
/// no leading dot).
pub fn is_image_name(name: &str) -> bool {
    let Some((stem, extension)) = name.rsplit_once('.') else {
        return false;
    };
    !stem.is_empty()
        && name.len() <= NAME_BYTES
        && !name.starts_with('.')
        && !name.contains("..")
        && IMAGE_EXTENSIONS.contains(&extension)
        && name
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || matches!(c, '-' | '_' | '.'))
}

/// An image on a line of its own: `![alt](attachments/NAME)`, spaces
/// around allowed.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ImageLine<'a> {
    /// The text between the brackets; may be empty.
    pub alt: &'a str,
    /// The file name in the attachments folder.
    pub name: &'a str,
}

/// The image `line` shows, when the whole line is an image in the
/// attachments folder. Images anywhere else (a web address, another
/// folder) are not shown, so a note never makes a connection or reads a file
/// outside its folder.
pub fn image_line(line: &str) -> Option<ImageLine<'_>> {
    let rest = line.trim().strip_prefix("![")?;
    let (alt, rest) = rest.split_once("](")?;
    let target = rest.strip_suffix(')')?;
    let name = target.strip_prefix(ATTACHMENTS_FOLDER)?.strip_prefix('/')?;
    if alt.contains(']') || !is_image_name(name) {
        return None;
    }
    Some(ImageLine { alt, name })
}

/// Every image file `text` refers to as `](attachments/NAME)`, wherever it
/// is on a line, so an image is never treated as unused while a note
/// mentions it (deleting a note moves only images no other note uses).
pub fn image_refs(text: &str) -> Vec<String> {
    let marker = format!("]({ATTACHMENTS_FOLDER}/");
    let mut names: Vec<String> = Vec::new();
    for (at, _) in text.match_indices(&marker) {
        let rest = &text[at + marker.len()..];
        let Some(end) = rest.find(')') else {
            continue;
        };
        let name = &rest[..end];
        if is_image_name(name) && !names.iter().any(|known| known == name) {
            names.push(name.to_string());
        }
    }
    names
}

/// Longest link a note opens, in bytes; longer ones are not links people type.
const LINK_BYTES: usize = 2048;

/// The web link to open for a link clicked in a note (docs/SPEC.md, "Notes",
/// Links), or `None`. Only `http://` and `https://` with a host are opened:
/// the link goes to the system's handler for it, so any other scheme
/// (`file:`, a custom protocol, a path) could start a program or open a file
/// named by whoever wrote the note. No spaces or control characters, which a
/// link found in the text never has.
pub fn web_link(link: &str) -> Option<&str> {
    let link = link.trim();
    if link.is_empty() || link.len() > LINK_BYTES {
        return None;
    }
    if link.chars().any(|c| c.is_whitespace() || c.is_control()) {
        return None;
    }
    let lower = link.to_ascii_lowercase();
    let rest = lower
        .strip_prefix("https://")
        .or_else(|| lower.strip_prefix("http://"))?;
    // The host: up to the first `/`, `?` or `#`, without any user part.
    let authority = rest.split(['/', '?', '#']).next().unwrap_or("");
    let host = authority.rsplit('@').next().unwrap_or("");
    if host.is_empty() || host.starts_with(':') || host.starts_with('.') {
        return None;
    }
    Some(link)
}

/// `text` with Windows line endings (CRLF) turned into `\n`, as the editor
/// uses, and whether it had any, so saving can put them back.
pub fn to_editor_text(text: &str) -> (String, bool) {
    if text.contains("\r\n") {
        (text.replace("\r\n", "\n"), true)
    } else {
        (text.to_string(), false)
    }
}

/// The editor's text as it goes back into the file: with CRLF line endings
/// if the file used them, so a note made in Notepad stays as it was.
pub fn to_file_text(text: &str, crlf: bool) -> String {
    let text = text.replace("\r\n", "\n");
    if crlf {
        text.replace('\n', "\r\n")
    } else {
        text
    }
}

/// How a note matches the list filter. Title matches list first.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum NoteMatch {
    /// Every word of the filter is in the title (or the filter is empty).
    Title,
    /// Every word is in the title or the text, at least one only in the text.
    Text,
}

/// Whether a note with `title` and `text` matches `filter`: every word of
/// the filter, ignoring case, in the title or the text (docs/SPEC.md, "Notes",
/// List). `None` when it does not match.
pub fn match_note(title: &str, text: &str, filter: &str) -> Option<NoteMatch> {
    let title = title.to_lowercase();
    let text = text.to_lowercase();
    let mut result = NoteMatch::Title;
    for word in filter.split_whitespace().map(str::to_lowercase) {
        if title.contains(&word) {
            continue;
        }
        if text.contains(&word) {
            result = NoteMatch::Text;
        } else {
            return None;
        }
    }
    Some(result)
}

/// One line of the note to show under its title in the list: the first line
/// after the title that contains a word of `filter`, or else the first line
/// with text after the title. Image lines are skipped. Shortened like the
/// title.
pub fn snippet(text: &str, filter: &str) -> String {
    let words: Vec<String> = filter.split_whitespace().map(str::to_lowercase).collect();
    let mut lines = text
        .lines()
        .map(str::trim)
        .filter(|line| !line.is_empty() && image_line(line).is_none());
    // The first line with text is the title.
    lines.next();
    let rest: Vec<&str> = lines.collect();
    let found = rest.iter().find(|line| {
        let line = line.to_lowercase();
        words.iter().any(|word| line.contains(word.as_str()))
    });
    let line = found.or(rest.first()).copied().unwrap_or("");
    line.chars().take(SNIPPET_CHARS).collect()
}

/// Longest snippet shown in the list, in characters (as item previews).
const SNIPPET_CHARS: usize = 120;

/// A secret found in text pasted into a note: the part to offer to move into
/// the vault, and what it looks like.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct PastedSecret<'a> {
    /// The pasted text, trimmed, or the one line of it that is secret.
    pub value: &'a str,
    /// What the secret was detected as, for the nudge's wording.
    pub kind: ValueKind,
}

/// Whether `pasted` is a secret by the rules that make a vault item secret
/// (its type, or a secret-named field in it; docs/SPEC.md, "Type detection"),
/// so the note can offer to move it into the vault (ADR 0005). The whole
/// paste is checked first; in a paste of several lines, then each line, and
/// the first secret line is the value.
pub fn secret_in_paste<'a>(
    pasted: &'a str,
    abbreviations: &Abbreviations,
) -> Option<PastedSecret<'a>> {
    let whole = pasted.trim();
    if whole.is_empty() {
        return None;
    }
    let check = |value: &'a str| {
        let kind = detect(value);
        abbreviations
            .is_secret_value(value, kind)
            .then_some(PastedSecret { value, kind })
    };
    check(whole).or_else(|| {
        whole
            .lines()
            .map(str::trim)
            .filter(|line| !line.is_empty() && line.len() < whole.len())
            .find_map(check)
    })
}

fn stem(name: &str) -> &str {
    name.strip_suffix(EXTENSION).unwrap_or(name)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn images_are_recognised_by_their_bytes() {
        assert_eq!(image_extension(b"\x89PNG\r\n\x1a\nrest"), Some("png"));
        assert_eq!(image_extension(&[0xFF, 0xD8, 0xFF, 0xE0]), Some("jpg"));
        assert_eq!(image_extension(b"GIF89a..."), Some("gif"));
        assert_eq!(
            image_extension(b"RIFF\x10\x00\x00\x00WEBPVP8 "),
            Some("webp")
        );
        // A name or a claimed type does not count: only the bytes.
        assert_eq!(image_extension(b"MZ\x90\x00 not an image"), None);
        assert_eq!(
            image_extension(b"<svg xmlns=\"http://www.w3.org/2000/svg\"/>"),
            None
        );
        assert_eq!(image_extension(b"RIFF\x10\x00\x00\x00WAVE"), None);
        assert_eq!(image_extension(b""), None);
    }

    #[test]
    fn image_names_follow_note_names_without_spaces() {
        let at = 1_796_740_325;
        assert_eq!(image_name(at, 0, "png", 1), "2026-12-08-143205.png");
        assert_eq!(image_name(at, 3600, "jpg", 2), "2026-12-08-153205-2.jpg");
        assert!(is_image_name(&image_name(at, 0, "webp", 7)));
    }

    #[test]
    fn image_names_cannot_leave_the_folder() {
        assert!(is_image_name("2026-12-08-143205.png"));
        assert!(is_image_name("diagram_v2.gif"));
        assert!(!is_image_name("../secret.png"));
        assert!(!is_image_name("a/b.png"));
        assert!(!is_image_name("a\\b.png"));
        assert!(!is_image_name(".hidden.png"));
        assert!(!is_image_name("a..png"));
        assert!(!is_image_name("C:x.png"));
        assert!(!is_image_name("with space.png"));
        assert!(!is_image_name("photo.PNG"));
        assert!(!is_image_name("run.exe"));
        assert!(!is_image_name("drawing.svg"));
        assert!(!is_image_name(".png"));
        assert!(!is_image_name("png"));
    }

    #[test]
    fn image_lines_are_whole_lines_in_the_attachments_folder() {
        assert_eq!(
            image_line("![](attachments/2026-12-08-143205.png)"),
            Some(ImageLine {
                alt: "",
                name: "2026-12-08-143205.png"
            })
        );
        assert_eq!(
            image_line("  ![Login screen](attachments/a-2.jpg)  "),
            Some(ImageLine {
                alt: "Login screen",
                name: "a-2.jpg"
            })
        );
        // Web addresses, other folders and text around the image are not shown.
        assert_eq!(image_line("![](https://example.com/a.png)"), None);
        assert_eq!(image_line("![](other/a.png)"), None);
        assert_eq!(image_line("![](attachments/../a.png)"), None);
        assert_eq!(image_line("see ![](attachments/a.png)"), None);
        assert_eq!(image_line("![](attachments/a.png) more"), None);
        assert_eq!(image_line("[link](attachments/a.png)"), None);
    }

    #[test]
    fn image_refs_find_every_mention_once() {
        let text = "![](attachments/a.png)\nsee ![x](attachments/b.jpg) and [file](attachments/a.png)\n![](attachments/../c.png)";
        assert_eq!(
            image_refs(text),
            vec!["a.png".to_string(), "b.jpg".to_string()]
        );
        assert!(image_refs("no images").is_empty());
    }

    #[test]
    fn titles_and_snippets_skip_image_lines() {
        let text =
            "![](attachments/a.png)\n# Login bug\n![shot](attachments/b.png)\nSteps to repeat";
        assert_eq!(title(text), "Login bug");
        assert_eq!(snippet(text, ""), "Steps to repeat");
        assert_eq!(title("![](attachments/a.png)"), "");
    }

    #[test]
    fn web_links_are_http_and_https_only() {
        assert_eq!(web_link("https://example.com"), Some("https://example.com"));
        assert_eq!(
            web_link(" http://example.com/a?b=1#c "),
            Some("http://example.com/a?b=1#c")
        );
        assert_eq!(
            web_link("HTTPS://Example.com/Path"),
            Some("HTTPS://Example.com/Path")
        );
        assert_eq!(
            web_link("https://203.0.113.7:8443/x"),
            Some("https://203.0.113.7:8443/x")
        );
        assert_eq!(
            web_link("https://[2001:db8::1]/"),
            Some("https://[2001:db8::1]/")
        );
        // Schemes that open files or start programs.
        assert_eq!(web_link("file:///C:/Windows/notepad.exe"), None);
        assert_eq!(web_link("ms-settings:privacy"), None);
        assert_eq!(web_link("javascript:alert(1)"), None);
        assert_eq!(web_link("C:\\tools\\run.exe"), None);
        assert_eq!(web_link("example.com"), None);
        // No host.
        assert_eq!(web_link("https://"), None);
        assert_eq!(web_link("https:///path"), None);
        assert_eq!(web_link("https://user@/x"), None);
        assert_eq!(web_link("https://:80/"), None);
        // Spaces, control characters, too long.
        assert_eq!(web_link("https://example.com/a b"), None);
        assert_eq!(web_link("https://example.com/\u{7}"), None);
        assert_eq!(web_link(""), None);
        let long = format!("https://example.com/{}", "a".repeat(LINK_BYTES));
        assert_eq!(web_link(&long), None);
    }

    #[test]
    fn file_names_use_local_time() {
        // 2026-12-08 14:32:05 UTC.
        let at = 1_796_740_325;
        assert_eq!(file_name(at, 0), "2026-12-08-143205.md");
        assert_eq!(file_name(at, 3600), "2026-12-08-153205.md");
        // West of UTC, early in the UTC day: still the day before locally.
        assert_eq!(file_name(at - 14 * 3600, -5 * 3600), "2026-12-07-193205.md");
        assert_eq!(file_name(0, 0), "1970-01-01-000000.md");
    }

    #[test]
    fn numbering_and_conflict_names() {
        assert_eq!(numbered("2026-12-08-143205.md", 1), "2026-12-08-143205.md");
        assert_eq!(
            numbered("2026-12-08-143205.md", 2),
            "2026-12-08-143205 2.md"
        );
        assert_eq!(
            changed_elsewhere_name("hosts.md", 1),
            "hosts (changed elsewhere).md"
        );
        assert_eq!(
            changed_elsewhere_name("hosts.md", 3),
            "hosts (changed elsewhere 3).md"
        );
        assert!(is_note_name(&changed_elsewhere_name("hosts.md", 2)));
    }

    #[test]
    fn note_names_stay_in_the_folder() {
        for good in [
            "2026-12-08-143205.md",
            "hosts.md",
            "plan (changed elsewhere).md",
        ] {
            assert!(is_note_name(good), "{good}");
        }
        for bad in [
            "",
            ".md",
            " .md",
            "notes.txt",
            "../vault.md",
            "..\\vault.md",
            "sub/note.md",
            "C:note.md",
            ".hidden.md",
            "trailing..md",
            "what?.md",
            "line\nbreak.md",
        ] {
            assert!(!is_note_name(bad), "{bad:?}");
        }
        assert!(!is_note_name(&format!("{}.md", "a".repeat(NAME_BYTES))));
    }

    #[test]
    fn title_is_the_first_line_with_text() {
        assert_eq!(title("\n\n  # Deploy plan  \nstep one"), "Deploy plan");
        assert_eq!(title("ssh admin@203.0.113.7\n"), "ssh admin@203.0.113.7");
        assert_eq!(title("   \n\t\n"), "");
        assert_eq!(title(&"x".repeat(200)).chars().count(), TITLE_CHARS);
    }

    #[test]
    fn filter_matches_every_word_title_first() {
        let text = "Deploy plan\nssh admin@203.0.113.7\nrestart nginx";
        assert_eq!(match_note("Deploy plan", text, ""), Some(NoteMatch::Title));
        assert_eq!(
            match_note("Deploy plan", text, "PLAN"),
            Some(NoteMatch::Title)
        );
        assert_eq!(
            match_note("Deploy plan", text, "deploy nginx"),
            Some(NoteMatch::Text)
        );
        assert_eq!(match_note("Deploy plan", text, "deploy redis"), None);
        assert!(NoteMatch::Title < NoteMatch::Text);
    }

    #[test]
    fn snippet_prefers_the_matching_line() {
        let text = "# Deploy plan\n\nssh admin@203.0.113.7\nrestart nginx\n";
        assert_eq!(snippet(text, ""), "ssh admin@203.0.113.7");
        assert_eq!(snippet(text, "NGINX"), "restart nginx");
        assert_eq!(snippet(text, "deploy"), "ssh admin@203.0.113.7");
        assert_eq!(snippet("only a title", "x"), "");
        assert_eq!(
            snippet(&format!("t\n{}", "y".repeat(300)), "")
                .chars()
                .count(),
            SNIPPET_CHARS
        );
    }

    #[test]
    fn pasted_secrets_are_found() {
        let abbreviations = Abbreviations::default();
        let found = |text: &str| secret_in_paste(text, &abbreviations).map(|s| s.value.to_string());
        assert_eq!(
            found("  DB_PASSWORD=fake-password-123\n"),
            Some("DB_PASSWORD=fake-password-123".into())
        );
        assert_eq!(
            found("restart steps\nexport API_TOKEN=fake-token-value\nthen check"),
            Some("export API_TOKEN=fake-token-value".into())
        );
        let url = "postgres://admin:fake-password-123@db.example.com/app";
        assert_eq!(found(url), Some(url.into()));
        assert_eq!(found("ssh admin@203.0.113.7"), None);
        assert_eq!(found("https://example.com/docs"), None);
        assert_eq!(found("   "), None);
    }

    #[test]
    fn line_endings_round_trip() {
        let (text, crlf) = to_editor_text("one\r\ntwo\r\n");
        assert_eq!((text.as_str(), crlf), ("one\ntwo\n", true));
        assert_eq!(to_file_text(&text, crlf), "one\r\ntwo\r\n");
        let (text, crlf) = to_editor_text("one\ntwo");
        assert!(!crlf);
        assert_eq!(to_file_text(&text, crlf), "one\ntwo");
    }
}
