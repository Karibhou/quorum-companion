//! Durable local diagnostics: one line per fault class in a small rolling file under the app
//! data dir, so a fault is still there after the window is closed or the app restarts.
//!
//! Local only (no exporter). The line is built from enums and numbers, never from free text, so
//! a meeting id, participant name, transcript or reply text, audio, URL or token cannot reach it
//! (see CONTRIBUTING.md on consent). The window still gets its own events; this is additive.

use std::fs::{self, File, OpenOptions};
use std::io::Write;
use std::path::{Path, PathBuf};
use std::sync::{Mutex, OnceLock};
use std::time::{SystemTime, UNIX_EPOCH};

use crate::hive::HiveError;

/// The file name of the current log; older ones are `diagnostics.log.1` (newest) to `.3`.
pub const LOG_FILE: &str = "diagnostics.log";
const MAX_BYTES: u64 = 256 * 1024;
const ROTATIONS: u32 = 3;

#[derive(Clone, Copy, Debug)]
pub enum Component {
    Capture,
    Send,
    Speech,
    Poll,
}

impl Component {
    fn as_str(self) -> &'static str {
        match self {
            Component::Capture => "capture",
            Component::Send => "send",
            Component::Speech => "speech",
            Component::Poll => "poll",
        }
    }
}

#[derive(Clone, Copy, Debug)]
pub enum Kind {
    Network,
    Gap,
    Status,
    Config,
    /// The capture helper stopped on its own.
    HelperExit,
    /// Reading the helper's frames failed.
    HelperRead,
    /// The send queue was full and audio was dropped.
    QueueFull,
    /// A spoken reply could not be played.
    Playback,
}

impl Kind {
    fn as_str(self) -> &'static str {
        match self {
            Kind::Network => "network",
            Kind::Gap => "gap",
            Kind::Status => "status",
            Kind::Config => "config",
            Kind::HelperExit => "helper_exit",
            Kind::HelperRead => "helper_read",
            Kind::QueueFull => "queue_full",
            Kind::Playback => "playback",
        }
    }
}

/// One fault, with bounded fields only.
#[derive(Clone, Copy, Debug)]
pub struct Event {
    pub component: Component,
    pub kind: Kind,
    pub attempt: Option<u32>,
    /// The hive's HTTP status class (`4xx`, `5xx`), never the message.
    pub status_class: Option<&'static str>,
}

impl Event {
    pub fn new(component: Component, kind: Kind) -> Self {
        Event {
            component,
            kind,
            attempt: None,
            status_class: None,
        }
    }

    pub fn attempt(mut self, attempt: u32) -> Self {
        self.attempt = Some(attempt);
        self
    }

    /// The event for a hive error; only its variant and status class are kept, not its text.
    pub fn from_hive(component: Component, error: &HiveError) -> Self {
        match error {
            HiveError::Gap { .. } => Event::new(component, Kind::Gap),
            HiveError::Status { status, .. } => Event {
                status_class: Some(status_class(*status)),
                ..Event::new(component, Kind::Status)
            },
            HiveError::Network(_) => Event::new(component, Kind::Network),
            HiveError::Config(_) => Event::new(component, Kind::Config),
        }
    }
}

fn status_class(status: u16) -> &'static str {
    match status {
        100..=199 => "1xx",
        200..=299 => "2xx",
        300..=399 => "3xx",
        400..=499 => "4xx",
        500..=599 => "5xx",
        _ => "other",
    }
}

/// The log line for an event at `unix_secs`.
pub fn format_event(unix_secs: u64, event: &Event) -> String {
    let mut line = format!(
        "ts={unix_secs} level=warn component={} kind={}",
        event.component.as_str(),
        event.kind.as_str()
    );
    if let Some(attempt) = event.attempt {
        line.push_str(&format!(" attempt={attempt}"));
    }
    if let Some(class) = event.status_class {
        line.push_str(&format!(" status={class}"));
    }
    line
}

struct Rolling {
    dir: PathBuf,
    file: File,
    len: u64,
}

impl Rolling {
    fn open(dir: &Path) -> std::io::Result<Self> {
        fs::create_dir_all(dir)?;
        let path = dir.join(LOG_FILE);
        let len = fs::metadata(&path).map(|m| m.len()).unwrap_or(0);
        let file = OpenOptions::new().create(true).append(true).open(path)?;
        Ok(Rolling {
            dir: dir.to_path_buf(),
            file,
            len,
        })
    }

    fn write_line(&mut self, line: &str) -> std::io::Result<()> {
        if self.len + line.len() as u64 + 1 > MAX_BYTES {
            self.rotate()?;
        }
        writeln!(self.file, "{line}")?;
        self.len += line.len() as u64 + 1;
        Ok(())
    }

    fn rotate(&mut self) -> std::io::Result<()> {
        let name = |n: u32| self.dir.join(format!("{LOG_FILE}.{n}"));
        let _ = fs::remove_file(name(ROTATIONS));
        for n in (1..ROTATIONS).rev() {
            let _ = fs::rename(name(n), name(n + 1));
        }
        let _ = fs::rename(self.dir.join(LOG_FILE), name(1));
        self.file = File::create(self.dir.join(LOG_FILE))?;
        self.len = 0;
        Ok(())
    }
}

static LOG: OnceLock<Mutex<Rolling>> = OnceLock::new();

/// Starts logging into `dir`. A log that cannot be opened is skipped: diagnostics must never
/// stop a capture.
pub fn init(dir: &Path) {
    if let Ok(rolling) = Rolling::open(dir) {
        let _ = LOG.set(Mutex::new(rolling));
    }
}

/// Records one fault. Does nothing before `init` or when the file cannot be written.
pub fn record(event: Event) {
    let Some(log) = LOG.get() else { return };
    let secs = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_secs())
        .unwrap_or(0);
    if let Ok(mut log) = log.lock() {
        let _ = log.write_line(&format_event(secs, &event));
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_line_has_only_bounded_fields() {
        let event = Event::new(Component::Send, Kind::Network).attempt(2);
        assert_eq!(
            format_event(1700000000, &event),
            "ts=1700000000 level=warn component=send kind=network attempt=2"
        );
        let event = Event::new(Component::Poll, Kind::Status);
        let event = Event {
            status_class: Some(status_class(503)),
            ..event
        };
        assert_eq!(
            format_event(1, &event),
            "ts=1 level=warn component=poll kind=status status=5xx"
        );
    }

    #[test]
    fn a_hive_error_never_puts_its_text_in_the_line() {
        let meeting = "mtg_7f3a9c-secret";
        let reply = "Betty says the budget is cut";
        let errors = [
            HiveError::Status {
                status: 409,
                message: format!("{meeting} {reply} https://hive.example/token=abc"),
            },
            HiveError::Network(format!("{meeting} {reply}")),
            HiveError::Config(format!("{meeting} {reply}")),
            HiveError::Gap { expected: 42 },
        ];
        for error in &errors {
            let line = format_event(1, &Event::from_hive(Component::Send, error).attempt(1));
            for secret in [meeting, reply, "hive.example", "token", "abc"] {
                assert!(!line.contains(secret), "{line} contains {secret}");
            }
        }
    }

    #[test]
    fn the_file_rolls_at_the_cap_and_keeps_few_rotations() {
        let dir = std::env::temp_dir().join(format!("quorum-diag-{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        let mut log = Rolling::open(&dir).unwrap();
        let line = "x".repeat(1000);
        for _ in 0..(MAX_BYTES as usize / 1000) * 6 {
            log.write_line(&line).unwrap();
        }
        assert!(fs::metadata(dir.join(LOG_FILE)).unwrap().len() <= MAX_BYTES);
        assert!(dir.join(format!("{LOG_FILE}.{ROTATIONS}")).exists());
        assert!(!dir.join(format!("{LOG_FILE}.{}", ROTATIONS + 1)).exists());
        let _ = fs::remove_dir_all(&dir);
    }
}
