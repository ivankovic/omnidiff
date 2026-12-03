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

//! Rejoins escape sequences that a slow terminal link split across reads (issue #130).
//!
//! Crossterm 0.29 commits a lone trailing `ESC` byte of a short `read()` as `KeyCode::Esc`
//! immediately (crossterm-rs/crossterm#993): the parser only waits for more bytes when the read
//! filled its whole buffer. Over `adb shell` - whose pty hands the process keypresses in tiny
//! chunks - an arrow key's `ESC [ A` can therefore surface as a standalone `Esc` followed by the
//! characters `[` and `A`, and `Esc` quits the viewer. Over ssh the same split happens
//! occasionally, which is why this is not gated on Android.
//!
//! The layer sits between crossterm's `EventStream` and the app: a bare `Esc` key press is held
//! for [`ESC_HOLD`] (vim's `ttimeoutlen` default) instead of being emitted at once. If the rest of
//! a sequence arrives within the window, its bytes are collected and re-mapped to the event the
//! sequence was - arrow keys, Home/End, PageUp/PageDown, Delete/Insert, BackTab, F-keys, SGR and
//! normal mouse reports, focus events. If nothing (or another key) follows in time, the held
//! `Esc` is emitted as-is, so a real Escape press still works, just up to [`ESC_HOLD`] later.
//!
//! Only `ESC [` (CSI) and `ESC O` (SS3) are rejoined, mirroring what crossterm's own parser
//! buffers; anything else after a held `Esc` is passed through as two events, as a split read
//! reports it today. A sequence that turns out unparseable is dropped, exactly as crossterm's
//! parser drops it when it arrives in one read.
//!
//! The state machine is time-injected (`feed`/`release` take `now`) so tests need no real clock.

use std::time::{Duration, Instant};

use crossterm::event::{
    Event as CrosstermEvent, KeyCode, KeyEvent, KeyEventKind, KeyModifiers, MouseButton,
    MouseEvent, MouseEventKind,
};

/// How long a bare `Esc` is held waiting for the rest of a sequence before it is emitted as a
/// real Escape press. 100 ms is vim's `ttimeoutlen` default; the tail of a split keypress follows
/// within a few milliseconds even over adb, so this only delays a genuine Escape, never loses it.
pub(crate) const ESC_HOLD: Duration = Duration::from_millis(100);

/// What is currently held back: a bare `Esc`, or the bytes of a sequence that opened with one.
enum Pending {
    Esc {
        event: KeyEvent,
        deadline: Instant,
    },
    Sequence {
        esc: KeyEvent,
        bytes: Vec<u8>,
        deadline: Instant,
    },
}

/// The rejoin layer around crossterm's event stream; see the module doc.
pub(crate) struct Rejoin {
    pending: Option<Pending>,
}

impl Rejoin {
    pub(crate) fn new() -> Self {
        Self { pending: None }
    }

    /// When the held `Esc` (or partial sequence) must be released if nothing more arrives, for
    /// the caller's timer. `None` when nothing is held.
    pub(crate) fn deadline(&self) -> Option<Instant> {
        match &self.pending {
            None => None,
            Some(Pending::Esc { deadline, .. }) | Some(Pending::Sequence { deadline, .. }) => {
                Some(*deadline)
            }
        }
    }

    /// Feed one event from crossterm at `now`; returns the events to emit now, in order - empty
    /// while an `Esc` is being held, otherwise the passthrough event(s).
    pub(crate) fn feed(&mut self, event: CrosstermEvent, now: Instant) -> Vec<CrosstermEvent> {
        let mut out = Vec::new();
        if self.deadline().is_some_and(|deadline| now >= deadline) {
            out.extend(self.release());
        }
        out.extend(self.feed_fresh(event, now));
        out
    }

    /// Release whatever is held right now - a bare `Esc`, or an `Esc` plus the partial tail
    /// collected so far (emitted as the individual keys a split read would have produced).
    pub(crate) fn release(&mut self) -> Vec<CrosstermEvent> {
        match self.pending.take() {
            None => Vec::new(),
            Some(Pending::Esc { event, .. }) => vec![CrosstermEvent::Key(event)],
            Some(Pending::Sequence { esc, bytes, .. }) => flush_sequence(esc, &bytes),
        }
    }

    fn feed_fresh(&mut self, event: CrosstermEvent, now: Instant) -> Vec<CrosstermEvent> {
        match self.pending.take() {
            None => {
                if let Some(key) = held_esc(&event) {
                    self.pending = Some(Pending::Esc {
                        event: key,
                        deadline: now + ESC_HOLD,
                    });
                    Vec::new()
                } else {
                    vec![event]
                }
            }
            Some(Pending::Esc { event: held, .. }) => {
                if let Some(byte) = sequence_start(&event) {
                    // `[` or `O` right after a held Esc: the tail of the sequence it opened.
                    self.pending = Some(Pending::Sequence {
                        esc: held,
                        bytes: vec![0x1b, byte],
                        deadline: now + ESC_HOLD,
                    });
                    Vec::new()
                } else if let Some(key) = held_esc(&event) {
                    // `ESC ESC` in one read is a single Esc in crossterm; keep only the latest.
                    self.pending = Some(Pending::Esc {
                        event: key,
                        deadline: now + ESC_HOLD,
                    });
                    Vec::new()
                } else {
                    // A real Esc followed by another key: both, as a split read reports them.
                    vec![CrosstermEvent::Key(held), event]
                }
            }
            Some(Pending::Sequence { esc, mut bytes, .. }) => {
                if let Some(byte) = tail_byte(&event) {
                    bytes.push(byte);
                    if sequence_complete(&bytes) {
                        self.pending = None;
                        match map_sequence(&bytes) {
                            Some(event) => vec![event],
                            // Unparseable: crossterm drops such a buffer whole when it arrives
                            // in one read, so drop it here too rather than leaking its bytes.
                            None => Vec::new(),
                        }
                    } else {
                        self.pending = Some(Pending::Sequence {
                            esc,
                            bytes,
                            deadline: now + ESC_HOLD,
                        });
                        Vec::new()
                    }
                } else {
                    // The sequence broke off (some other event arrived): emit what was held,
                    // then let the new event start fresh (it may be another Esc to hold).
                    self.pending = None;
                    let mut out = flush_sequence(esc, &bytes);
                    out.extend(self.feed_fresh(event, now));
                    out
                }
            }
        }
    }
}

/// The `Esc` key press `event` is, if it is one to hold (a release is passed through untouched).
fn held_esc(event: &CrosstermEvent) -> Option<KeyEvent> {
    match event {
        CrosstermEvent::Key(key)
            if key.code == KeyCode::Esc && key.kind != KeyEventKind::Release =>
        {
            Some(*key)
        }
        _ => None,
    }
}

/// The byte `event` contributes to a sequence: a plain ASCII character key. Crossterm reports an
/// uppercase letter with `SHIFT` set, so that modifier is accepted for it and dropped.
fn tail_byte(event: &CrosstermEvent) -> Option<u8> {
    if let CrosstermEvent::Key(key) = event
        && key.kind != KeyEventKind::Release
        && let KeyCode::Char(c) = key.code
        && c.is_ascii()
        && (key.modifiers.is_empty() || (key.modifiers == KeyModifiers::SHIFT && c.is_uppercase()))
    {
        Some(c as u8)
    } else {
        None
    }
}

/// Whether `event` opens a sequence after a held Esc: `[` (CSI) or `O` (SS3).
fn sequence_start(event: &CrosstermEvent) -> Option<u8> {
    match tail_byte(event) {
        Some(byte @ (b'[' | b'O')) => Some(byte),
        _ => None,
    }
}

/// Whether the collected `bytes` (starting `ESC`, then `[` or `O`) form a complete sequence,
/// following the same branches crossterm's parser takes on the third byte.
fn sequence_complete(bytes: &[u8]) -> bool {
    match bytes[1] {
        b'O' => bytes.len() >= 3,
        b'[' => match bytes.get(2) {
            // `ESC [ [` + one of A..=E (F1-F5 in some terminals).
            Some(b'[') => bytes.len() >= 4,
            // Normal mouse report: `ESC [ M Cb Cx Cy`.
            Some(b'M') => bytes.len() >= 6,
            // SGR mouse report: ends on M (press) or m (release).
            Some(b'<') => matches!(bytes.last(), Some(b'M' | b'm')),
            // Single-character finals: arrows, Home/End, BackTab, focus, F1/F2/F4 (`F` is in
            // `D..=H` already).
            Some(b'D'..=b'H' | b'Z' | b'I' | b'O' | b'P' | b'Q' | b'S') => bytes.len() >= 3,
            // A parameterised CSI (digits, `;`, `<`, `?`, ...): ends on a final byte 0x40..=0x7E.
            _ => matches!(bytes.last(), Some(byte) if (0x40..=0x7e).contains(byte)),
        },
        _ => true,
    }
}

/// Emit a held Esc plus the bytes collected after it as the individual keys a split read would
/// have produced (crossterm adds `SHIFT` to uppercase characters).
fn flush_sequence(esc: KeyEvent, bytes: &[u8]) -> Vec<CrosstermEvent> {
    let mut out = vec![CrosstermEvent::Key(esc)];
    for &byte in &bytes[1..] {
        let c = char::from_u32(u32::from(byte)).expect("ASCII byte");
        let modifiers = if c.is_uppercase() {
            KeyModifiers::SHIFT
        } else {
            KeyModifiers::NONE
        };
        out.push(CrosstermEvent::Key(KeyEvent::new(
            KeyCode::Char(c),
            modifiers,
        )));
    }
    out
}

/// Map a complete sequence to the event it is, or `None` to drop it (crossterm's parser drops an
/// unparseable buffer whole). The mappings mirror crossterm 0.29's `parse.rs`.
fn map_sequence(bytes: &[u8]) -> Option<CrosstermEvent> {
    match bytes[1] {
        b'O' => ss3_key(*bytes.get(2)?),
        b'[' => csi_key(&bytes[2..]),
        _ => None,
    }
}

/// `ESC O c`: SS3 keys.
fn ss3_key(c: u8) -> Option<CrosstermEvent> {
    let code = match c {
        b'A' => KeyCode::Up,
        b'B' => KeyCode::Down,
        b'C' => KeyCode::Right,
        b'D' => KeyCode::Left,
        b'H' => KeyCode::Home,
        b'F' => KeyCode::End,
        b'P'..=b'S' => KeyCode::F(1 + c - b'P'),
        _ => return None,
    };
    Some(key(code, KeyModifiers::NONE))
}

/// `ESC [` + `body`: CSI sequences.
fn csi_key(body: &[u8]) -> Option<CrosstermEvent> {
    match body.first()? {
        b'A'..=b'D' | b'H' | b'F' => {
            let code = match body[0] {
                b'A' => KeyCode::Up,
                b'B' => KeyCode::Down,
                b'C' => KeyCode::Right,
                b'D' => KeyCode::Left,
                b'H' => KeyCode::Home,
                _ => KeyCode::End,
            };
            Some(key(code, KeyModifiers::NONE))
        }
        b'Z' => Some(key(KeyCode::BackTab, KeyModifiers::SHIFT)),
        // Kitty-protocol legacy functional keys.
        b'P' => Some(key(KeyCode::F(1), KeyModifiers::NONE)),
        b'Q' => Some(key(KeyCode::F(2), KeyModifiers::NONE)),
        b'S' => Some(key(KeyCode::F(4), KeyModifiers::NONE)),
        b'I' => Some(CrosstermEvent::FocusGained),
        b'O' => Some(CrosstermEvent::FocusLost),
        // `ESC [ [` + A..=E: F1-F5.
        b'[' => match body.get(1) {
            Some(c @ b'A'..=b'E') => Some(key(KeyCode::F(1 + c - b'A'), KeyModifiers::NONE)),
            _ => None,
        },
        // Normal (X10) mouse report: `M Cb Cx Cy` after the `[`.
        b'M' if body.len() == 6 => normal_mouse(body),
        // SGR mouse report: `< Cb ; Cx ; Cy` then M/m.
        b'<' => sgr_mouse(body),
        // Parameterised CSI: digits or `;`, ending on a final byte.
        b'0'..=b'9' | b';' => match body.last()? {
            b'~' => special_key(body),
            b'M' => rxvt_mouse(body),
            b'A'..=b'D' | b'F' | b'H' | b'P' | b'Q' | b'R' | b'S' => modifier_key(body),
            _ => None,
        },
        // `?`-prefixed sequences are terminal responses (device attributes, kitty flags), not
        // input; crossterm consumes them internally, so drop them here too.
        _ => None,
    }
}

/// `ESC [ <params> ~`: Home/End/Insert/Delete/PageUp/PageDown/F-keys.
fn special_key(body: &[u8]) -> Option<CrosstermEvent> {
    let params = std::str::from_utf8(&body[..body.len() - 1]).ok()?;
    let mut split = params.split(';');
    let first: u8 = split.next()?.parse().ok()?;
    let code = match first {
        1 | 7 => KeyCode::Home,
        2 => KeyCode::Insert,
        3 => KeyCode::Delete,
        4 | 8 => KeyCode::End,
        5 => KeyCode::PageUp,
        6 => KeyCode::PageDown,
        v @ 11..=15 => KeyCode::F(v - 10),
        v @ 17..=21 => KeyCode::F(v - 11),
        v @ 23..=26 => KeyCode::F(v - 12),
        v @ 28..=29 => KeyCode::F(v - 15),
        v @ 31..=34 => KeyCode::F(v - 17),
        _ => return None,
    };
    let modifiers = match split.next() {
        Some(mask) => parse_modifiers(mask.split(':').next()?.parse().ok()?),
        None => KeyModifiers::NONE,
    };
    Some(key(code, modifiers))
}

/// `ESC [ <params> <final>`: a modified special key, e.g. `ESC [ 1 ; 5 A` is Ctrl+Up.
fn modifier_key(body: &[u8]) -> Option<CrosstermEvent> {
    let final_byte = *body.last()?;
    let code = match final_byte {
        b'A' => KeyCode::Up,
        b'B' => KeyCode::Down,
        b'C' => KeyCode::Right,
        b'D' => KeyCode::Left,
        b'F' => KeyCode::End,
        b'H' => KeyCode::Home,
        b'P' => KeyCode::F(1),
        b'Q' => KeyCode::F(2),
        b'R' => KeyCode::F(3),
        b'S' => KeyCode::F(4),
        _ => return None,
    };
    let params: Vec<&str> = std::str::from_utf8(&body[..body.len() - 1])
        .ok()?
        .split(';')
        .collect();
    let mask = if params.len() >= 2 {
        params[1].split(':').next()?.parse().ok()?
    } else if let Some(first) = params.first() {
        if first.is_empty() {
            1
        } else {
            first.parse().ok()?
        }
    } else {
        1
    };
    Some(key(code, parse_modifiers(mask)))
}

fn key(code: KeyCode, modifiers: KeyModifiers) -> CrosstermEvent {
    CrosstermEvent::Key(KeyEvent::new(code, modifiers))
}

/// Crossterm's modifier mask: the param minus one, bits for shift/alt/ctrl/super/hyper/meta.
fn parse_modifiers(mask: u8) -> KeyModifiers {
    let mask = mask.saturating_sub(1);
    let mut modifiers = KeyModifiers::empty();
    if mask & 1 != 0 {
        modifiers |= KeyModifiers::SHIFT;
    }
    if mask & 2 != 0 {
        modifiers |= KeyModifiers::ALT;
    }
    if mask & 4 != 0 {
        modifiers |= KeyModifiers::CONTROL;
    }
    if mask & 8 != 0 {
        modifiers |= KeyModifiers::SUPER;
    }
    if mask & 16 != 0 {
        modifiers |= KeyModifiers::HYPER;
    }
    if mask & 32 != 0 {
        modifiers |= KeyModifiers::META;
    }
    modifiers
}

/// Crossterm's `Cb` byte: button, dragging and modifiers of a mouse report.
fn parse_cb(cb: u8) -> Option<(MouseEventKind, KeyModifiers)> {
    let button_number = (cb & 0b0000_0011) | ((cb & 0b1100_0000) >> 4);
    let dragging = cb & 0b0010_0000 == 0b0010_0000;
    let kind = match (button_number, dragging) {
        (0, false) => MouseEventKind::Down(MouseButton::Left),
        (1, false) => MouseEventKind::Down(MouseButton::Middle),
        (2, false) => MouseEventKind::Down(MouseButton::Right),
        (0, true) => MouseEventKind::Drag(MouseButton::Left),
        (1, true) => MouseEventKind::Drag(MouseButton::Middle),
        (2, true) => MouseEventKind::Drag(MouseButton::Right),
        (3, false) => MouseEventKind::Up(MouseButton::Left),
        (3, true) | (4, true) | (5, true) => MouseEventKind::Moved,
        (4, false) => MouseEventKind::ScrollUp,
        (5, false) => MouseEventKind::ScrollDown,
        (6, false) => MouseEventKind::ScrollLeft,
        (7, false) => MouseEventKind::ScrollRight,
        _ => return None,
    };
    let mut modifiers = KeyModifiers::empty();
    if cb & 0b0000_0100 != 0 {
        modifiers |= KeyModifiers::SHIFT;
    }
    if cb & 0b0000_1000 != 0 {
        modifiers |= KeyModifiers::ALT;
    }
    if cb & 0b0001_0000 != 0 {
        modifiers |= KeyModifiers::CONTROL;
    }
    Some((kind, modifiers))
}

/// Normal (X10) mouse: body is `M Cb Cx Cy` (6 bytes including the `M`).
fn normal_mouse(body: &[u8]) -> Option<CrosstermEvent> {
    let cb = body[1].checked_sub(32)?;
    let (kind, modifiers) = parse_cb(cb)?;
    let column = u16::from(body[2].saturating_sub(32)).saturating_sub(1);
    let row = u16::from(body[3].saturating_sub(32)).saturating_sub(1);
    Some(CrosstermEvent::Mouse(MouseEvent {
        kind,
        column,
        row,
        modifiers,
    }))
}

/// SGR mouse: body is `< Cb ; Cx ; Cy` followed by M (press) or m (release).
fn sgr_mouse(body: &[u8]) -> Option<CrosstermEvent> {
    let params = std::str::from_utf8(&body[1..body.len() - 1]).ok()?;
    let mut split = params.split(';');
    let cb: u8 = split.next()?.parse().ok()?;
    let (mut kind, modifiers) = parse_cb(cb)?;
    let column: u16 = split.next()?.parse().ok()?;
    let row: u16 = split.next()?.parse().ok()?;
    if body.last() == Some(&b'm')
        && let MouseEventKind::Down(button) = kind
    {
        kind = MouseEventKind::Up(button);
    }
    Some(CrosstermEvent::Mouse(MouseEvent {
        kind,
        column: column.saturating_sub(1),
        row: row.saturating_sub(1),
        modifiers,
    }))
}

/// rxvt mouse: body is `Cb ; Cx ; Cy` followed by `M`.
fn rxvt_mouse(body: &[u8]) -> Option<CrosstermEvent> {
    let params = std::str::from_utf8(&body[..body.len() - 1]).ok()?;
    let mut split = params.split(';');
    let cb: u8 = split.next()?.parse::<u8>().ok()?.checked_sub(32)?;
    let (kind, modifiers) = parse_cb(cb)?;
    let column: u16 = split.next()?.parse().ok()?;
    let row: u16 = split.next()?.parse().ok()?;
    Some(CrosstermEvent::Mouse(MouseEvent {
        kind,
        column: column.saturating_sub(1),
        row: row.saturating_sub(1),
        modifiers,
    }))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn esc() -> CrosstermEvent {
        CrosstermEvent::Key(KeyEvent::new(KeyCode::Esc, KeyModifiers::NONE))
    }

    fn char_event(c: char) -> CrosstermEvent {
        let modifiers = if c.is_uppercase() {
            KeyModifiers::SHIFT
        } else {
            KeyModifiers::NONE
        };
        CrosstermEvent::Key(KeyEvent::new(KeyCode::Char(c), modifiers))
    }

    /// Feed `events` one at a time, `step` apart, starting at `t0`; then release whatever is
    /// still held, as the caller's timer would when the window lapses.
    fn run(events: &[CrosstermEvent], t0: Instant, step: Duration) -> Vec<CrosstermEvent> {
        let mut rejoin = Rejoin::new();
        let mut out = Vec::new();
        for (index, event) in events.iter().enumerate() {
            out.extend(rejoin.feed(event.clone(), t0 + step * index as u32));
        }
        out.extend(rejoin.release());
        out
    }

    fn key_code(event: &CrosstermEvent) -> KeyCode {
        match event {
            CrosstermEvent::Key(key) => key.code,
            other => panic!("expected a key, got {other:?}"),
        }
    }

    #[test]
    fn a_split_arrow_key_is_rejoined_into_one_key() {
        let t0 = Instant::now();
        // ESC, then 10ms later '[', then 'B': Down, and no Esc in between.
        let out = run(
            &[esc(), char_event('['), char_event('B')],
            t0,
            Duration::from_millis(10),
        );
        assert_eq!(out.len(), 1);
        assert_eq!(key_code(&out[0]), KeyCode::Down);
    }

    #[test]
    fn an_unsplit_arrow_key_passes_through_crossterm_untouched() {
        // When the whole sequence arrives in one read, crossterm already parsed it; the rejoin
        // layer only ever sees the resulting key.
        let t0 = Instant::now();
        let down = CrosstermEvent::Key(KeyEvent::new(KeyCode::Down, KeyModifiers::NONE));
        let out = run(std::slice::from_ref(&down), t0, Duration::from_millis(10));
        assert_eq!(out, vec![down]);
    }

    #[test]
    fn a_lone_esc_is_released_once_the_window_lapses() {
        let t0 = Instant::now();
        let mut rejoin = Rejoin::new();
        assert!(rejoin.feed(esc(), t0).is_empty(), "the Esc is held");
        assert_eq!(rejoin.deadline(), Some(t0 + ESC_HOLD));
        // Nothing arrives within the window: the timer fires and the Esc comes out.
        let out = rejoin.feed(
            CrosstermEvent::Resize(80, 24),
            t0 + ESC_HOLD + Duration::from_millis(1),
        );
        assert_eq!(out.len(), 2, "the held Esc, then the resize: {out:?}");
        assert_eq!(key_code(&out[0]), KeyCode::Esc);
    }

    #[test]
    fn an_esc_followed_by_another_key_passes_both_through() {
        let t0 = Instant::now();
        let out = run(
            &[
                esc(),
                CrosstermEvent::Key(KeyEvent::new(KeyCode::Char('q'), KeyModifiers::NONE)),
            ],
            t0,
            Duration::from_millis(10),
        );
        assert_eq!(out.len(), 2);
        assert_eq!(key_code(&out[0]), KeyCode::Esc);
        assert_eq!(key_code(&out[1]), KeyCode::Char('q'));
    }

    #[test]
    fn a_split_sequence_with_parameters_maps_its_modifiers() {
        // `ESC [ 1 ; 5 A` split after the Esc, and again mid-params: Ctrl+Up.
        let t0 = Instant::now();
        let events = [
            esc(),
            char_event('['),
            char_event('1'),
            char_event(';'),
            char_event('5'),
            char_event('A'),
        ];
        let out = run(&events, t0, Duration::from_millis(10));
        assert_eq!(out.len(), 1);
        match &out[0] {
            CrosstermEvent::Key(key) => {
                assert_eq!(key.code, KeyCode::Up);
                assert_eq!(key.modifiers, KeyModifiers::CONTROL);
            }
            other => panic!("expected a key, got {other:?}"),
        }
    }

    #[test]
    fn special_and_ss3_keys_are_mapped() {
        let t0 = Instant::now();
        let cases: &[(&[char], KeyCode)] = &[
            (&['[', '3', '~'], KeyCode::Delete),
            (&['[', '5', '~'], KeyCode::PageUp),
            (&['[', '6', '~'], KeyCode::PageDown),
            (&['[', 'Z'], KeyCode::BackTab),
            (&['O', 'A'], KeyCode::Up),
            (&['O', 'P'], KeyCode::F(1)),
            (&['[', 'H'], KeyCode::Home),
            (&['[', 'F'], KeyCode::End),
        ];
        for (tail, wanted) in cases {
            let mut events = vec![esc()];
            events.extend(tail.iter().map(|&c| char_event(c)));
            let out = run(&events, t0, Duration::from_millis(10));
            assert_eq!(out.len(), 1, "tail {tail:?}");
            assert_eq!(key_code(&out[0]), *wanted, "tail {tail:?}");
        }
    }

    #[test]
    fn a_split_sgr_mouse_report_is_rebuilt() {
        // `ESC [ < 0 ; 2 ; 5 M` split byte by byte: a left press at column 1, row 4.
        let t0 = Instant::now();
        let events = [
            esc(),
            char_event('['),
            char_event('<'),
            char_event('0'),
            char_event(';'),
            char_event('2'),
            char_event(';'),
            char_event('5'),
            char_event('M'),
        ];
        let out = run(&events, t0, Duration::from_millis(10));
        assert_eq!(out.len(), 1);
        match &out[0] {
            CrosstermEvent::Mouse(mouse) => {
                assert_eq!(mouse.kind, MouseEventKind::Down(MouseButton::Left));
                assert_eq!((mouse.column, mouse.row), (1, 4));
            }
            other => panic!("expected a mouse event, got {other:?}"),
        }
    }

    #[test]
    fn an_unparseable_sequence_is_dropped_like_crossterm_drops_it() {
        let t0 = Instant::now();
        let out = run(
            &[esc(), char_event('['), char_event('a')],
            t0,
            Duration::from_millis(10),
        );
        assert!(
            out.is_empty(),
            "crossterm errors on `ESC [ a` and emits nothing: {out:?}"
        );
    }

    #[test]
    fn an_incomplete_sequence_at_the_window_end_emits_the_esc_and_the_tail_chars() {
        let t0 = Instant::now();
        let mut rejoin = Rejoin::new();
        assert!(rejoin.feed(esc(), t0).is_empty());
        assert!(
            rejoin
                .feed(char_event('['), t0 + Duration::from_millis(10))
                .is_empty()
        );
        assert!(
            rejoin
                .feed(char_event('1'), t0 + Duration::from_millis(20))
                .is_empty()
        );
        // The window lapses mid-sequence: release what was held.
        let out = rejoin.release();
        let codes: Vec<KeyCode> = out.iter().map(key_code).collect();
        assert_eq!(
            codes,
            vec![KeyCode::Esc, KeyCode::Char('['), KeyCode::Char('1')]
        );
    }

    #[test]
    fn a_double_esc_is_one_esc() {
        // `ESC ESC` in one read is a single Esc in crossterm; split, it must not become two.
        let t0 = Instant::now();
        let out = run(&[esc(), esc()], t0, Duration::from_millis(10));
        assert_eq!(out.len(), 1);
        assert_eq!(key_code(&out[0]), KeyCode::Esc);
    }

    #[test]
    fn a_sequence_broken_by_another_event_flushes_the_esc_then_the_event() {
        let t0 = Instant::now();
        let mut rejoin = Rejoin::new();
        assert!(rejoin.feed(esc(), t0).is_empty());
        assert!(
            rejoin
                .feed(char_event('['), t0 + Duration::from_millis(10))
                .is_empty()
        );
        let resize = CrosstermEvent::Resize(100, 30);
        let out = rejoin.feed(resize.clone(), t0 + Duration::from_millis(20));
        let codes: Vec<KeyCode> = out
            .iter()
            .filter(|event| matches!(event, CrosstermEvent::Key(_)))
            .map(key_code)
            .collect();
        assert_eq!(codes, vec![KeyCode::Esc, KeyCode::Char('[')]);
        assert!(out.contains(&resize));
    }
}
