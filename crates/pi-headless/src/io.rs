#![forbid(unsafe_code)]

use std::io::{self, Write};

/// Writes headless command output to separate stdout and stderr sinks.
pub trait HeadlessWriter {
    /// Writes bytes to stdout.
    ///
    /// # Errors
    ///
    /// Returns any I/O error produced by the underlying stdout sink.
    fn stdout(&mut self, bytes: &[u8]) -> io::Result<()>;

    /// Writes bytes to stderr.
    ///
    /// # Errors
    ///
    /// Returns any I/O error produced by the underlying stderr sink.
    fn stderr(&mut self, bytes: &[u8]) -> io::Result<()>;
}

/// A [`HeadlessWriter`] backed by the current process stdout and stderr.
#[derive(Debug, Default)]
pub struct StdHeadlessWriter;

impl HeadlessWriter for StdHeadlessWriter {
    fn stdout(&mut self, bytes: &[u8]) -> io::Result<()> {
        let stdout = io::stdout();
        let mut stdout = stdout.lock();
        stdout.write_all(bytes)
    }

    fn stderr(&mut self, bytes: &[u8]) -> io::Result<()> {
        let stderr = io::stderr();
        let mut stderr = stderr.lock();
        stderr.write_all(bytes)
    }
}
