//! What stops the editor: Ctrl+C, a request from the system to end, or the terminal's `q` key.
//! Each of them saves and stops in the same way.

use std::io;
use std::sync::Arc;
use tokio::sync::Notify;

/// Stops the editor from another thread, as Ctrl+C does.
#[derive(Clone, Default)]
pub struct StopHandle(Arc<Notify>);

impl StopHandle {
    pub fn new() -> Self {
        Self::default()
    }

    /// Asks the editor to save and stop. A request made before the editor listens is kept.
    pub fn request(&self) {
        self.0.notify_one();
    }
}

/// The ways a stop arrives, listened to from before the editor's address is announced, so that
/// none is lost.
pub struct StopSignals {
    requested: StopHandle,
    #[cfg(unix)]
    interrupt: tokio::signal::unix::Signal,
    #[cfg(unix)]
    terminate: tokio::signal::unix::Signal,
    #[cfg(windows)]
    ctrl_c: tokio::signal::windows::CtrlC,
    #[cfg(windows)]
    ctrl_break: tokio::signal::windows::CtrlBreak,
    /// The console window is being closed: Windows allows a few seconds to save.
    #[cfg(windows)]
    ctrl_close: tokio::signal::windows::CtrlClose,
}

impl StopSignals {
    #[cfg(unix)]
    pub fn listen(requested: StopHandle) -> io::Result<Self> {
        use tokio::signal::unix::{SignalKind, signal};
        Ok(StopSignals {
            requested,
            interrupt: signal(SignalKind::interrupt())?,
            terminate: signal(SignalKind::terminate())?,
        })
    }

    #[cfg(windows)]
    pub fn listen(requested: StopHandle) -> io::Result<Self> {
        use tokio::signal::windows::{ctrl_break, ctrl_c, ctrl_close};
        Ok(StopSignals {
            requested,
            ctrl_c: ctrl_c()?,
            ctrl_break: ctrl_break()?,
            ctrl_close: ctrl_close()?,
        })
    }

    /// Waits for the next stop.
    pub async fn next(&mut self) {
        #[cfg(unix)]
        tokio::select! {
            _ = self.requested.0.notified() => {}
            _ = self.interrupt.recv() => {}
            _ = self.terminate.recv() => {}
        }
        #[cfg(windows)]
        tokio::select! {
            _ = self.requested.0.notified() => {}
            _ = self.ctrl_c.recv() => {}
            _ = self.ctrl_break.recv() => {}
            _ = self.ctrl_close.recv() => {}
        }
    }
}

/// Keeps Ctrl+C in the editor's terminal away from a program the editor starts, such as Krita or
/// the native player, which must go on running.
pub trait OwnProcessGroup {
    fn own_process_group(&mut self) -> &mut Self;
}

impl OwnProcessGroup for std::process::Command {
    #[cfg(unix)]
    fn own_process_group(&mut self) -> &mut Self {
        use std::os::unix::process::CommandExt;
        self.process_group(0)
    }

    #[cfg(windows)]
    fn own_process_group(&mut self) -> &mut Self {
        use std::os::windows::process::CommandExt;
        // A new process group does not get the console's Ctrl+C.
        const CREATE_NEW_PROCESS_GROUP: u32 = 0x0000_0200;
        self.creation_flags(CREATE_NEW_PROCESS_GROUP)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[tokio::test]
    async fn a_request_made_before_listening_is_kept() {
        let handle = StopHandle::new();
        handle.request();
        let mut signals = StopSignals::listen(handle).expect("signals can be listened to");
        tokio::time::timeout(std::time::Duration::from_secs(1), signals.next())
            .await
            .expect("the early request stops");
    }
}
