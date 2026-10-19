//! Messages and progress on stderr.

use std::fmt::Display;
use std::io::{self, IsTerminal, Write};
use std::path::Path;
#[cfg(test)]
use std::sync::Arc;
use std::sync::Mutex;

/// A path as shown in messages: control and invisible characters escaped,
/// newlines included, so a file name can neither fake nor break a status
/// line.
pub fn shown(path: &Path) -> String {
    scene::Escaped(&path.to_string_lossy()).to_string()
}

/// Where status lines and progress go. Shared by the rayon workers.
pub struct Reporter {
    sink: Mutex<Sink>,
}

struct Sink {
    out: Box<dyn Write + Send>,
    /// Rewrite one progress line with `\r` (a terminal) instead of printing
    /// a line per tenth of the work.
    interactive: bool,
    /// Progress line currently shown (interactive mode).
    progress_shown: bool,
    /// Last tenth of the work reported (line mode).
    last_tenth: Option<usize>,
}

impl Reporter {
    /// Reports to stderr.
    pub fn stderr() -> Self {
        let interactive = io::stderr().is_terminal();
        Self::new(Box::new(io::stderr()), interactive)
    }

    /// Reports into a shared buffer (tests).
    #[cfg(test)]
    pub fn buffer() -> (Self, Arc<Mutex<Vec<u8>>>) {
        let buffer = Arc::new(Mutex::new(Vec::new()));
        let writer = SharedBuffer(Arc::clone(&buffer));
        (Self::new(Box::new(writer), false), buffer)
    }

    fn new(out: Box<dyn Write + Send>, interactive: bool) -> Self {
        Self {
            sink: Mutex::new(Sink {
                out,
                interactive,
                progress_shown: false,
                last_tenth: None,
            }),
        }
    }

    /// Prints one status line (or several, separated by `\n`). Paths and
    /// file names come from the command line and the file system, so control
    /// and invisible characters are escaped as in scene errors.
    pub fn line(&self, message: impl Display) {
        let text = message.to_string();
        let escaped: Vec<String> = text
            .split('\n')
            .map(|line| scene::Escaped(line).to_string())
            .collect();
        let mut sink = self.lock();
        sink.end_progress();
        let _ = writeln!(sink.out, "{}", escaped.join("\n"));
    }

    /// Reports `done` of `total` tiles finished.
    pub fn progress(&self, done: usize, total: usize) {
        let mut sink = self.lock();
        if sink.interactive {
            let _ = write!(sink.out, "\rtiles {done}/{total}");
            let _ = sink.out.flush();
            sink.progress_shown = true;
            if done == total {
                sink.end_progress();
            }
            return;
        }
        let tenth = (done * 10).checked_div(total).unwrap_or(10);
        if sink.last_tenth.is_none_or(|last| tenth > last) {
            sink.last_tenth = Some(tenth);
            let _ = writeln!(sink.out, "tiles {done}/{total}");
        }
    }

    fn lock(&self) -> std::sync::MutexGuard<'_, Sink> {
        // A panic while holding the lock leaves a usable sink.
        self.sink
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner())
    }
}

impl Sink {
    fn end_progress(&mut self) {
        if self.progress_shown {
            let _ = writeln!(self.out);
            self.progress_shown = false;
        }
    }
}

/// A `Write` into a shared buffer.
#[cfg(test)]
struct SharedBuffer(Arc<Mutex<Vec<u8>>>);

#[cfg(test)]
impl Write for SharedBuffer {
    fn write(&mut self, buf: &[u8]) -> io::Result<usize> {
        self.0.lock().unwrap().extend_from_slice(buf);
        Ok(buf.len())
    }

    fn flush(&mut self) -> io::Result<()> {
        Ok(())
    }
}

/// The text written so far into a [`Reporter::buffer`].
#[cfg(test)]
pub fn text(buffer: &Arc<Mutex<Vec<u8>>>) -> String {
    String::from_utf8_lossy(&buffer.lock().unwrap()).into_owned()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn line_mode_reports_each_tenth_once() {
        let (reporter, buffer) = Reporter::buffer();
        for done in 1..=40 {
            reporter.progress(done, 40);
        }
        reporter.line("done");
        let out = text(&buffer);
        // One line per tenth (0 through 10), then the status line.
        assert_eq!(out.lines().count(), 12, "{out}");
        assert!(out.starts_with("tiles 1/40\ntiles 4/40\n"), "{out}");
        assert!(out.ends_with("tiles 40/40\ndone\n"), "{out}");
    }
}
