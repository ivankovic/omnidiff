/*  This file is part of the OmniDiff code diffing tool.
 *
 *  Copyright (C) 2026 Marko Ivankovic
 *
 *  This program is free software: you can redistribute it and/or modify
 *  it under the terms of the GNU Affero General Public License as published by
 *  the Free Software Foundation, version 3 of the License.
 *
 *  This program is distributed in the hope that it will be useful,
 *  but WITHOUT ANY WARRANTY; without even the implied warranty of
 *  MERCHANTABILITY or FITNESS FOR A PARTICULAR PURPOSE.  See the
 *  GNU Affero General Public License for more details.
 *
 *  You should have received a copy of the GNU Affero General Public License
 *  along with this program.  If not, see <https://www.gnu.org/licenses/>.
 */

//! A split escape sequence does not quit the viewer, end to end (issue #130): over `adb shell`'s
//! pty an arrow key's `ESC [ B` can arrive as a read of just the `0x1B` byte, which crossterm
//! reports as a standalone `Esc` - and `Esc` quits. The input layer now holds a bare `Esc` briefly
//! and rejoins the tail, so the split arrow still moves the cursor, and only a real `Esc` (nothing
//! following it) quits.
//!
//! The pseudo-terminal comes from util-linux `script`, like `tui_select`; the two writes of a
//! "split" key are separated by a sleep, so the child reads the `ESC` alone first - the same shape
//! adb's pty produces. Linux only: BSD `script` (macOS) does not share the flags.
#![cfg(target_os = "linux")]

use std::io::{Read, Write};
use std::path::Path;
use std::process::{Child, Command, Stdio};
use std::sync::mpsc::{self, Receiver};
use std::time::{Duration, Instant};

/// The last text of the viewer's footer, as in `tui_idle`: once it is out, the whole first frame
/// is.
const FRAME_DRAWN: &str = "q:quit";

/// The footer's cursor row before any key.
const FIRST_ROW: &str = "Ln 1, Col 1";

/// Long enough for a debug build to diff the fixture and settle on a loaded machine.
const TIMEOUT: Duration = Duration::from_secs(30);

/// An idle viewer is silent (issue #72), so once the first frame has been out this long, any
/// output at all after a key is the frame that key drew.
const SILENCE: Duration = Duration::from_millis(1500);

/// Between the two halves of a "split" key: small enough to land well inside the input layer's
/// hold window even on a loaded runner, large enough that the pty delivers the halves separately.
const SPLIT_GAP: Duration = Duration::from_millis(50);

/// Kills the viewer however the test ends, as in `tui_select`: a failed assertion would otherwise
/// leave `script` and omnidiff running, holding the inherited stderr open.
struct Viewer(Child);

impl Drop for Viewer {
    fn drop(&mut self) {
        let _ = self.0.kill();
        let _ = self.0.wait();
    }
}

/// The viewer on the README's example diff, its output arriving on the receiver in chunks.
fn start_viewer() -> (Viewer, Receiver<Vec<u8>>, tempfile::TempDir) {
    let fixture = Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("src/test/data/diffs/handmade/python-refactoring");
    let home = tempfile::tempdir().expect("temp dir");
    let mut child = Command::new("script")
        // -q: no banner, -f: flush every write, -e: omnidiff's exit status, -c: the command.
        .args([
            "-qfec",
            r#"stty cols 200 rows 40; exec "$OMNIDIFF" "$BEFORE" "$AFTER""#,
            "/dev/null",
        ])
        .env_clear()
        .env("PATH", std::env::var_os("PATH").unwrap_or_default())
        .env("HOME", home.path())
        .env("OMNIDIFF_CONFIG", home.path().join("config.toml"))
        .env("TERM", "xterm-256color")
        .env("OMNIDIFF", env!("CARGO_BIN_EXE_omnidiff"))
        .env("BEFORE", fixture.join("before.py.test"))
        .env("AFTER", fixture.join("after.py.test"))
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::inherit())
        .spawn()
        .expect("util-linux `script` provides the pseudo-terminal; is it installed?");
    let mut stdout = child.stdout.take().expect("piped stdout");
    let (sender, chunks) = mpsc::channel();
    std::thread::spawn(move || {
        let mut chunk = [0u8; 4096];
        while let Ok(read) = stdout.read(&mut chunk) {
            if read == 0 || sender.send(chunk[..read].to_vec()).is_err() {
                break;
            }
        }
    });
    (Viewer(child), chunks, home)
}

fn send(viewer: &mut Viewer, keys: &[u8]) {
    let stdin = viewer.0.stdin.as_mut().expect("piped stdin");
    stdin.write_all(keys).expect("send keys");
    stdin.flush().expect("flush keys");
}

/// Reads until `wanted` has arrived; panics at `deadline`.
fn read_until(chunks: &Receiver<Vec<u8>>, output: &mut Vec<u8>, wanted: &str, deadline: Instant) {
    while !String::from_utf8_lossy(output).contains(wanted) {
        match chunks.recv_timeout(deadline.saturating_duration_since(Instant::now())) {
            Ok(chunk) => output.extend(chunk),
            Err(error) => panic!(
                "no {wanted:?} ({error:?}); omnidiff wrote:\n{}",
                String::from_utf8_lossy(output).escape_debug()
            ),
        }
    }
}

/// Waits for `SILENCE` with no output at all, so the first frame has settled; panics if the
/// output never falls silent by `deadline` or the viewer exits.
fn wait_for_silence(chunks: &Receiver<Vec<u8>>, deadline: Instant) {
    loop {
        match chunks.recv_timeout(SILENCE) {
            Ok(_) => {}
            Err(mpsc::RecvTimeoutError::Timeout) => return,
            Err(mpsc::RecvTimeoutError::Disconnected) => panic!("omnidiff exited while idle"),
        }
        assert!(Instant::now() < deadline, "the first frame never settled");
    }
}

#[test]
fn a_split_arrow_key_navigates_instead_of_quitting_and_a_lone_esc_still_quits() {
    let (mut viewer, chunks, _home) = start_viewer();
    let deadline = Instant::now() + TIMEOUT;
    let mut output = Vec::new();
    read_until(&chunks, &mut output, FRAME_DRAWN, deadline);
    read_until(&chunks, &mut output, FIRST_ROW, deadline);
    wait_for_silence(&chunks, deadline);

    // Down arrow, split the way adb's pty delivers it: the ESC byte alone, then the tail - and
    // once more split in the middle of the tail.
    send(&mut viewer, b"\x1b");
    std::thread::sleep(SPLIT_GAP);
    send(&mut viewer, b"[B");
    std::thread::sleep(SPLIT_GAP);
    send(&mut viewer, b"\x1b");
    std::thread::sleep(SPLIT_GAP);
    send(&mut viewer, b"[");
    std::thread::sleep(SPLIT_GAP);
    send(&mut viewer, b"B");

    // Both Downs were rejoined and handled: the cursor moved, so frames came out - and the
    // viewer did not quit on the standalone Esc bytes it saw. Only the changed cells are sent,
    // so any output at all after a key is the frame that key drew.
    match chunks.recv_timeout(deadline.saturating_duration_since(Instant::now())) {
        Ok(chunk) => assert!(!chunk.is_empty()),
        Err(error) => panic!("no frame after the split arrow keys ({error:?})"),
    }
    assert!(
        viewer.0.try_wait().expect("try_wait").is_none(),
        "the viewer quit on a split arrow key"
    );

    // A real Esc with nothing following it still quits - once the hold window has lapsed.
    send(&mut viewer, b"\x1b");
    let status = viewer.0.wait().expect("wait for script");
    assert!(status.success(), "omnidiff exited with {status}");
}
