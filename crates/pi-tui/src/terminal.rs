#![forbid(unsafe_code)]

use std::{io, io::stdout};

use crossterm::{
    cursor::{Hide, Show},
    execute,
    terminal::{EnterAlternateScreen, LeaveAlternateScreen, disable_raw_mode, enable_raw_mode},
};

use crate::TuiError;

pub trait TerminalLifecycle {
    /// Enters the terminal mode needed by the TUI.
    ///
    /// # Errors
    ///
    /// Returns terminal setup errors from the concrete backend.
    fn enter(&mut self) -> io::Result<()>;

    /// Restores terminal state.
    ///
    /// # Errors
    ///
    /// Returns terminal restoration errors from the concrete backend.
    fn leave(&mut self) -> io::Result<()>;
}

#[derive(Debug, Default, Clone, Copy)]
pub struct CrosstermTerminalLifecycle;

impl TerminalLifecycle for CrosstermTerminalLifecycle {
    fn enter(&mut self) -> io::Result<()> {
        enable_raw_mode()?;
        if let Err(error) = execute!(stdout(), EnterAlternateScreen, Hide) {
            let _ = disable_raw_mode();
            return Err(error);
        }
        Ok(())
    }

    fn leave(&mut self) -> io::Result<()> {
        let restore_result = execute!(stdout(), Show, LeaveAlternateScreen);
        let raw_result = disable_raw_mode();

        restore_result?;
        raw_result
    }
}

#[derive(Debug, Default, Clone, Copy)]
pub struct NoopTerminalLifecycle;

impl TerminalLifecycle for NoopTerminalLifecycle {
    fn enter(&mut self) -> io::Result<()> {
        Ok(())
    }

    fn leave(&mut self) -> io::Result<()> {
        Ok(())
    }
}

#[derive(Debug)]
pub struct TerminalGuard<L>
where
    L: TerminalLifecycle,
{
    lifecycle: Option<L>,
    active: bool,
}

impl<L> TerminalGuard<L>
where
    L: TerminalLifecycle,
{
    /// Starts terminal lifecycle management.
    ///
    /// # Errors
    ///
    /// Returns terminal setup errors from the lifecycle implementation.
    pub fn start(mut lifecycle: L) -> io::Result<Self> {
        lifecycle.enter()?;
        Ok(Self {
            lifecycle: Some(lifecycle),
            active: true,
        })
    }

    /// Restores terminal state before consuming the guard.
    ///
    /// # Errors
    ///
    /// Returns terminal restoration errors from the lifecycle implementation.
    pub fn finish(mut self) -> io::Result<L> {
        self.restore()?;
        self.active = false;
        self.lifecycle
            .take()
            .ok_or_else(|| io::Error::other("terminal lifecycle already finished"))
    }

    fn restore(&mut self) -> io::Result<()> {
        if !self.active {
            return Ok(());
        }

        self.active = false;
        if let Some(lifecycle) = self.lifecycle.as_mut() {
            lifecycle.leave()?;
        }
        Ok(())
    }
}

impl<L> Drop for TerminalGuard<L>
where
    L: TerminalLifecycle,
{
    fn drop(&mut self) {
        let _ = self.restore();
    }
}

/// Runs an operation while terminal lifecycle restoration is guaranteed by RAII.
///
/// # Errors
///
/// Returns terminal setup errors or operation errors.
pub fn run_with_terminal<L, F, T>(lifecycle: L, operation: F) -> Result<T, TuiError>
where
    L: TerminalLifecycle,
    F: FnOnce() -> Result<T, TuiError>,
{
    let _guard = TerminalGuard::start(lifecycle)?;
    operation()
}
