//! The text selected in the app the user is in, read through UI Automation
//! (docs/decisions/0008-save-from-selection.md). The save hotkey uses it as
//! the value, so a value can be saved without copying it first.
//!
//! UI Automation asks the focused control (or, failing that, its nearest
//! ancestor with a text pattern, such as a browser's document) for its
//! selection: no clipboard, no key presses, so the value never reaches
//! clipboard history. Apps whose controls do not expose a text pattern
//! (some Electron, Java and custom drawn apps), elevated windows and
//! password fields give nothing; for those the caller presses copy in the
//! app instead (`clipboard::copy_selection`). Each miss is logged with its
//! reason, never with text.

#![allow(unsafe_code)]

use std::fmt;
use std::sync::Mutex;
use std::sync::mpsc::{self, Sender};
use std::thread;
use std::time::Duration;

use zeroize::Zeroizing;

/// How long the hotkey waits for the answer before showing the popup with
/// the clipboard instead. UI Automation calls go into the other app; the
/// first one into an app is slow (it sets up the connection, and browsers
/// build their accessibility tree then), so this is not much shorter.
const TIMEOUT: Duration = Duration::from_millis(400);

/// Why no selection was read. Logged, so a user who sees "from clipboard"
/// can find out why; holds no text.
#[derive(Debug)]
#[cfg_attr(not(windows), allow(dead_code))]
enum Miss {
    /// Not Windows, or the UI Automation thread could not start.
    Unavailable,
    /// The other app did not answer within [`TIMEOUT`].
    Timeout,
    /// No element has keyboard focus (or it could not be asked).
    NoFocus,
    /// Neither the focused element nor its ancestors offer a text pattern;
    /// names the UI framework (e.g. "Win32", "Chrome", "XAML") and class.
    NoTextPattern { framework: String, class: String },
    /// A text pattern, but nothing is selected.
    Empty,
    /// The selection is longer than tuck takes.
    TooLong,
}

impl fmt::Display for Miss {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Unavailable => write!(f, "UI Automation is not available"),
            Self::Timeout => write!(f, "the app did not answer in time"),
            Self::NoFocus => write!(f, "no focused element"),
            Self::NoTextPattern { framework, class } => write!(
                f,
                "the focused element has no text pattern (framework {framework:?}, class {class:?})"
            ),
            Self::Empty => write!(f, "nothing selected"),
            Self::TooLong => write!(f, "the selection is too long"),
        }
    }
}

type Answer = Result<Zeroizing<String>, Miss>;

/// What UI Automation found out about the selection.
#[derive(Debug)]
pub enum Read {
    /// The selected text.
    Text(Zeroizing<String>),
    /// UI Automation could not tell (no text pattern, an app that keeps
    /// its text to itself, nothing selected as far as it can see): worth
    /// pressing copy in the app.
    Unknown,
    /// Pressing copy would not help: the app is not answering, or the
    /// selection is too long to take.
    Skip,
}

/// Reads the selection on a thread of its own that lives as long as the
/// app: COM and the UI Automation client are set up once, at startup, so
/// the hotkey does not pay for them.
pub struct Reader {
    requests: Mutex<Option<Sender<Sender<Answer>>>>,
}

impl fmt::Debug for Reader {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("Reader").finish_non_exhaustive()
    }
}

impl Reader {
    /// Starts the reading thread. If it cannot start, every read is `None`.
    pub fn start() -> Self {
        let (sender, receiver) = mpsc::channel::<Sender<Answer>>();
        let started = thread::Builder::new()
            .name("selection".into())
            .spawn(move || imp::serve(&receiver))
            .is_ok();
        Self {
            requests: Mutex::new(started.then_some(sender)),
        }
    }

    /// The selected text in the focused window, if UI Automation can read
    /// a non-empty one (call before showing the popup, which takes focus).
    /// Misses other than an empty selection are logged.
    pub fn read(&self) -> Read {
        match self.ask().and_then(|text| clean(&text).ok_or(Miss::Empty)) {
            Ok(text) => Read::Text(text),
            // Apps built on web views (Electron) can report an empty
            // selection while text is selected, so this is not trusted.
            // Nothing selected is the usual case, not worth a log line.
            Err(Miss::Empty) => Read::Unknown,
            Err(miss @ (Miss::Timeout | Miss::TooLong)) => {
                crate::log::info(&format!("no selection for the save box: {miss}"));
                Read::Skip
            }
            Err(miss) => {
                crate::log::info(&format!("UI Automation found no selection: {miss}"));
                Read::Unknown
            }
        }
    }

    fn ask(&self) -> Answer {
        let (reply, answer) = mpsc::channel();
        let sent = self
            .requests
            .lock()
            .ok()
            .and_then(|requests| requests.as_ref()?.send(reply).ok());
        if sent.is_none() {
            return Err(Miss::Unavailable);
        }
        // A late answer goes to a dropped channel and is thrown away.
        answer.recv_timeout(TIMEOUT).unwrap_or(Err(Miss::Timeout))
    }
}

/// Drops line breaks at the end, which browsers add when a whole line or
/// paragraph is selected by triple-click, and refuses blank text.
pub fn clean(text: &str) -> Option<Zeroizing<String>> {
    let trimmed = text.trim_end_matches(['\r', '\n']);
    if trimmed.trim().is_empty() {
        return None;
    }
    Some(Zeroizing::new(trimmed.to_string()))
}

/// Changes every time any app writes to the clipboard, so a copy can be
/// told from no copy. Always 0 on other platforms.
pub fn clipboard_sequence() -> u32 {
    #[cfg(windows)]
    {
        // SAFETY: plain query without arguments.
        unsafe { windows::Win32::System::DataExchange::GetClipboardSequenceNumber() }
    }
    #[cfg(not(windows))]
    {
        0
    }
}

/// Whether the clipboard holds text or nothing at all, so putting back its
/// text afterwards loses nothing that matters (an image or copied files
/// would be lost). Always true on other platforms.
pub fn clipboard_is_text_or_empty() -> bool {
    #[cfg(windows)]
    {
        use windows::Win32::System::DataExchange::{
            CountClipboardFormats, IsClipboardFormatAvailable,
        };
        /// `CF_UNICODETEXT`, which Windows also offers for plain `CF_TEXT`.
        const UNICODE_TEXT: u32 = 13;
        // SAFETY: plain queries; neither needs the clipboard to be open.
        unsafe { CountClipboardFormats() == 0 || IsClipboardFormatAvailable(UNICODE_TEXT).is_ok() }
    }
    #[cfg(not(windows))]
    {
        true
    }
}

#[cfg(windows)]
mod imp {
    use std::sync::mpsc::{Receiver, Sender};

    use windows::Win32::System::Com::{
        CLSCTX_INPROC_SERVER, COINIT_MULTITHREADED, CoCreateInstance, CoInitializeEx,
        CoUninitialize,
    };
    use windows::Win32::UI::Accessibility::{
        CUIAutomation, IUIAutomation, IUIAutomation2, IUIAutomationElement,
        IUIAutomationTextPattern, IUIAutomationTreeWalker, UIA_TextPatternId,
    };
    use windows::core::Interface;
    use zeroize::Zeroizing;

    use super::{Answer, Miss, TIMEOUT};

    /// Longer selections are ignored rather than cut short, so a value is
    /// never saved truncated without notice. In UTF-16 units, as UI
    /// Automation counts.
    const MAX_LEN: i32 = 100_000;

    /// How far up from the focused element to look for a text pattern.
    const MAX_ANCESTORS: usize = 8;

    /// Answers requests until the app quits.
    pub fn serve(requests: &Receiver<Sender<Answer>>) {
        // SAFETY: initializes COM for this thread only; the matching
        // CoUninitialize runs at the end, after `client` is dropped.
        let initialized = unsafe { CoInitializeEx(None, COINIT_MULTITHREADED) }.is_ok();
        if !initialized {
            for reply in requests {
                let _ = reply.send(Err(Miss::Unavailable));
            }
            return;
        }
        {
            let client = Client::new();
            for reply in requests {
                let answer = client
                    .as_ref()
                    .map_or(Err(Miss::Unavailable), Client::selection);
                let _ = reply.send(answer);
            }
        }
        // SAFETY: pairs with the successful CoInitializeEx above, on the
        // same thread; every COM object of this thread is dropped by now.
        unsafe { CoUninitialize() };
    }

    struct Client {
        automation: IUIAutomation,
        walker: IUIAutomationTreeWalker,
    }

    impl Client {
        fn new() -> Option<Self> {
            // SAFETY: COM is initialized on this thread (see `serve`); the
            // objects are released when dropped.
            unsafe {
                let automation: IUIAutomation =
                    CoCreateInstance(&CUIAutomation, None, CLSCTX_INPROC_SERVER).ok()?;
                // Fail fast on a hung app instead of UI Automation's own
                // default of several seconds, which would block the next
                // request too. Windows 8 and later; best effort.
                if let Ok(automation) = automation.cast::<IUIAutomation2>() {
                    let ms = u32::try_from(TIMEOUT.as_millis()).unwrap_or(u32::MAX);
                    let _ = automation.SetConnectionTimeout(ms);
                    let _ = automation.SetTransactionTimeout(ms);
                }
                let walker = automation.ControlViewWalker().ok()?;
                Some(Self { automation, walker })
            }
        }

        fn selection(&self) -> Answer {
            // SAFETY: plain COM method calls on live interfaces; each
            // returns an error instead of a dangling result.
            let focused =
                unsafe { self.automation.GetFocusedElement() }.map_err(|_| Miss::NoFocus)?;
            let pattern = self.text_pattern(&focused)?;
            // SAFETY: as above.
            let ranges = unsafe { pattern.GetSelection() }.map_err(|_| Miss::Empty)?;
            // SAFETY: as above.
            let count = unsafe { ranges.Length() }.map_err(|_| Miss::Empty)?;
            let mut text = Zeroizing::new(String::new());
            for index in 0..count {
                // SAFETY: `index` is within the array's length; as above.
                let part = unsafe {
                    let Ok(range) = ranges.GetElement(index) else {
                        continue;
                    };
                    // One unit more than allowed, to tell a selection that
                    // is exactly at the limit from a longer one.
                    let Ok(part) = range.GetText(MAX_LEN + 1) else {
                        continue;
                    };
                    part
                };
                let part = Zeroizing::new(part.to_string());
                if part.is_empty() {
                    continue;
                }
                if !text.is_empty() {
                    text.push('\n');
                }
                text.push_str(&part);
                if text.encode_utf16().count() > MAX_LEN.unsigned_abs() as usize {
                    return Err(Miss::TooLong);
                }
            }
            Ok(text)
        }

        /// The text pattern of `element` or of its nearest ancestor that has
        /// one: in browsers and many apps focus sits on a link or pane
        /// inside the document that owns the selection.
        fn text_pattern(
            &self,
            element: &IUIAutomationElement,
        ) -> Result<IUIAutomationTextPattern, Miss> {
            let mut current = element.clone();
            for _ in 0..=MAX_ANCESTORS {
                // SAFETY: plain COM method calls on live interfaces.
                if let Ok(pattern) = unsafe { current.GetCurrentPatternAs(UIA_TextPatternId) } {
                    return Ok(pattern);
                }
                // SAFETY: as above; the root's parent is an error.
                match unsafe { self.walker.GetParentElement(&current) } {
                    Ok(parent) => current = parent,
                    Err(_) => break,
                }
            }
            // SAFETY: as above. Names only, for the log.
            let (framework, class) = unsafe {
                (
                    element
                        .CurrentFrameworkId()
                        .map(|s| s.to_string())
                        .unwrap_or_default(),
                    element
                        .CurrentClassName()
                        .map(|s| s.to_string())
                        .unwrap_or_default(),
                )
            };
            Err(Miss::NoTextPattern { framework, class })
        }
    }
}

#[cfg(not(windows))]
mod imp {
    use std::sync::mpsc::{Receiver, Sender};

    use super::{Answer, Miss};

    pub fn serve(requests: &Receiver<Sender<Answer>>) {
        for reply in requests {
            let _ = reply.send(Err(Miss::Unavailable));
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn trailing_line_breaks_are_dropped() {
        let text = clean("203.0.113.7\r\n");
        assert_eq!(text.as_deref().map(String::as_str), Some("203.0.113.7"));
    }

    #[test]
    fn inner_and_leading_text_is_kept() {
        let text = clean("  line one\nline two");
        assert_eq!(
            text.as_deref().map(String::as_str),
            Some("  line one\nline two")
        );
    }

    #[test]
    fn blank_selection_is_none() {
        assert!(clean(" \r\n").is_none());
        assert!(clean("").is_none());
    }

    #[test]
    fn reader_without_ui_automation_is_unknown() {
        // On Windows this asks the real focused app, so only elsewhere.
        if cfg!(not(windows)) {
            assert!(matches!(Reader::start().read(), Read::Unknown));
        }
    }

    #[test]
    #[ignore = "manual: select text in another app within 3 seconds (Windows)"]
    fn reads_the_selection_of_the_focused_app() {
        let reader = Reader::start();
        thread::sleep(Duration::from_secs(3));
        let answer = reader.ask();
        match &answer {
            Ok(text) => println!("selected {} characters", text.chars().count()),
            Err(miss) => println!("no selection: {miss}"),
        }
        assert!(answer.is_ok());
    }
}
