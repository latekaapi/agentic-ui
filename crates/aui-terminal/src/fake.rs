//! [`FakePty`] — a recorded session played back as a [`TerminalBackend`].
//!
//! A capture has no shell to run, and a screenshot has to look the same
//! every time. So the fake owns a *script*: a list of [`ScriptChunk`]s, each a
//! timestamp and the bytes the terminal produced at it, complete with OSC 133
//! markers and SGR colour. The bytes go through the terminal exactly as a
//! real pty's would.
//!
//! Playback runs [`REPLAY_SPEED`] times faster than the recording, so a
//! long transcript finishes inside a screenshot delay.

use std::path::Path;
use std::time::{Duration, Instant};

use crate::backend::{TermEvent, TerminalBackend};

/// Replay runs this much faster than the session was recorded: a
/// twenty-second transcript lands inside a four-second screenshot delay.
#[cfg_attr(not(test), expect(dead_code))]
pub(crate) const REPLAY_SPEED: f64 = 5.0;

/// One recorded burst of output: the bytes, and how far into the session they
/// arrived.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ScriptChunk {
    /// Offset from the start of the session.
    pub at: Duration,
    /// The raw bytes, OSC 133 markers and SGR escapes included.
    pub bytes: Vec<u8>,
}

impl ScriptChunk {
    /// A chunk at `ms` milliseconds carrying `text`.
    pub fn new(ms: u64, text: impl Into<String>) -> Self {
        Self { at: Duration::from_millis(ms), bytes: text.into().into_bytes() }
    }
}

/// A [`TerminalBackend`] that replays a [`ScriptChunk`] list.
///
/// [`poll`](TerminalBackend::poll) hands back whatever the script has reached
/// by now, one timestamp per call, so a caller polling on a UI timer watches
/// the output arrive one burst after another. [`write`](TerminalBackend::write)
/// and [`resize`](TerminalBackend::resize) are accepted and ignored: a
/// recording cannot answer.
#[cfg_attr(not(test), allow(dead_code))]
pub(crate) struct FakePty {
    script: Vec<ScriptChunk>,
    next: usize,
    /// Wall-clock instant the replay started; `None` until the first poll.
    origin: Option<Instant>,
    speed: f64,
}

impl FakePty {
    /// A fake replaying `script`.
    #[cfg_attr(not(test), expect(dead_code))]
    pub(crate) fn new(script: Vec<ScriptChunk>) -> Self {
        Self { script, next: 0, origin: None, speed: REPLAY_SPEED }
    }

    /// The script being replayed, so a test can drive it without a timer.
    #[expect(dead_code)]
    pub(crate) fn script(&self) -> &[ScriptChunk] {
        &self.script
    }
}

impl TerminalBackend for FakePty {
    /// Rewinds the recording and starts it. The shell and cwd are recorded
    /// into the transcript already, so both arguments are ignored.
    fn spawn(&mut self, _shell: &str, _cwd: &Path) -> std::io::Result<()> {
        self.next = 0;
        self.origin = Some(Instant::now());
        Ok(())
    }

    /// Ignored: a recording cannot answer input.
    fn write(&mut self, _bytes: &[u8]) {}

    /// Ignored: the recording was made at one size.
    fn resize(&mut self, _cols: u16, _rows: u16) {}

    fn poll(&mut self) -> Vec<TermEvent> {
        let origin = *self.origin.get_or_insert_with(Instant::now);
        let elapsed = origin.elapsed().mul_f64(self.speed);
        // One recorded timestamp per poll: the chunks of the next timestamp
        // the replay has reached, nothing past it.
        let mut out = Vec::new();
        if let Some(at) = self.script.get(self.next).map(|c| c.at).filter(|at| *at <= elapsed) {
            while self.script.get(self.next).map(|c| c.at) == Some(at) {
                out.push(TermEvent::Output(self.script[self.next].bytes.clone()));
                self.next += 1;
            }
        }
        out
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn polling_a_fake_hands_the_script_over_one_timestamp_at_a_time() {
        let script = vec![
            ScriptChunk::new(0, "a"),
            ScriptChunk::new(0, "b"),
            ScriptChunk::new(50, "c"),
            ScriptChunk::new(100, "d"),
        ];
        let mut fake = FakePty::new(script);
        fake.spawn("/bin/zsh", Path::new("/")).unwrap();
        let mut polls: Vec<Vec<u8>> = Vec::new();
        // The replay is time-driven, so poll until the recording is drained.
        let deadline = Instant::now() + Duration::from_secs(10);
        while fake.next < fake.script.len() && Instant::now() < deadline {
            let bytes: Vec<u8> = fake
                .poll()
                .into_iter()
                .flat_map(|event| match event {
                    TermEvent::Output(bytes) => bytes,
                    _ => Vec::new(),
                })
                .collect();
            if !bytes.is_empty() {
                polls.push(bytes);
            }
            std::thread::sleep(Duration::from_millis(5));
        }
        assert_eq!(fake.next, fake.script.len(), "the whole script was replayed");
        assert_eq!(polls, vec![b"ab".to_vec(), b"c".to_vec(), b"d".to_vec()], "one timestamp per poll, in order");
    }
}
