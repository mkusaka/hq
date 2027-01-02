use std::collections::HashMap;
use std::ffi::OsString;
use std::fs::{File, OpenOptions};
use std::io::{self, Read, Write};
use std::os::unix::ffi::OsStrExt;
use std::os::unix::io::AsRawFd;
use std::path::Path;
use std::process::{Command, Stdio};

use anyhow::{Context, Result, anyhow, bail};

// Autowrap is off so that a row never spans two lines: rendering moves the cursor relatively.
const ENTER_SCREEN: &[u8] = b"\x1b[?25l\x1b[?7l";
// The cursor rests on the first picker row between frames, so this erases the whole picker.
const LEAVE_SCREEN: &[u8] = b"\r\x1b[J\x1b[?7h\x1b[?25h";
const MIN_HEIGHT: usize = 10;

pub fn run(items: Vec<OsString>, initial_query: String) -> Result<Option<OsString>> {
    if items.is_empty() {
        return Ok(None);
    }
    let executable = std::env::current_exe().context("cannot locate the rhq executable")?;
    let mut terminal = Terminal::open().context("cannot start the interactive picker")?;
    let mut state = State::new(items, initial_query);
    state.set_matches(filter(&executable, &state.items, &state.query)?);
    let mut frame = Vec::new();
    // Fixed while the picker is open so that every frame covers the previous one.
    let height = (terminal.size().0 * 2 / 5).max(MIN_HEIGHT);
    loop {
        let (rows, cols) = terminal.size();
        let rows = height.min(rows);
        let list_height = rows.saturating_sub(2);
        state.ensure_visible(list_height);
        render(&mut frame, &state, rows, cols, list_height);
        terminal.write(&frame)?;
        match read_key(&mut terminal)? {
            Key::Char(c) => {
                state.push_char(c);
                state.refilter(&executable)?;
            }
            Key::Backspace => {
                if state.backspace() {
                    state.refilter(&executable)?;
                }
            }
            Key::Clear => {
                if state.clear() {
                    state.refilter(&executable)?;
                }
            }
            Key::DeleteWord => {
                if state.delete_word() {
                    state.refilter(&executable)?;
                }
            }
            Key::Up => state.move_by(-1),
            Key::Down => state.move_by(1),
            Key::PageUp => {
                state.move_by(-isize::try_from(list_height.max(1)).unwrap_or(isize::MAX))
            }
            Key::PageDown => {
                state.move_by(isize::try_from(list_height.max(1)).unwrap_or(isize::MAX))
            }
            Key::Home => state.select(0),
            Key::End => state.select(usize::MAX),
            Key::Enter => {
                return Ok(state
                    .selected_item()
                    .map(|index| state.items[index].clone()));
            }
            Key::Cancel => return Ok(None),
            Key::Ignore => {}
        }
    }
}

struct State {
    items: Vec<OsString>,
    query: String,
    matches: Vec<usize>,
    selected: usize,
    offset: usize,
}

impl State {
    fn new(items: Vec<OsString>, query: String) -> Self {
        let matches = (0..items.len()).collect();
        Self {
            items,
            query,
            matches,
            selected: 0,
            offset: 0,
        }
    }

    fn set_matches(&mut self, matches: Vec<usize>) {
        self.matches = matches;
        self.selected = 0;
        self.offset = 0;
    }

    fn refilter(&mut self, executable: &Path) -> Result<()> {
        let matches = filter(executable, &self.items, &self.query)?;
        self.set_matches(matches);
        Ok(())
    }

    fn push_char(&mut self, c: char) {
        self.query.push(c);
    }

    fn backspace(&mut self) -> bool {
        self.query.pop().is_some()
    }

    fn clear(&mut self) -> bool {
        let changed = !self.query.is_empty();
        self.query.clear();
        changed
    }

    fn delete_word(&mut self) -> bool {
        if self.query.is_empty() {
            return false;
        }
        let trimmed = self.query.trim_end_matches(char::is_whitespace);
        let word_start = trimmed.rfind(char::is_whitespace).map_or(0, |i| {
            let whitespace = trimmed[i..].chars().next().map_or(1, char::len_utf8);
            i + whitespace
        });
        self.query.truncate(word_start);
        true
    }

    fn selected_item(&self) -> Option<usize> {
        self.matches.get(self.selected).copied()
    }

    fn move_by(&mut self, delta: isize) {
        if self.matches.is_empty() {
            return;
        }
        let last = self.matches.len() - 1;
        self.selected = self.selected.saturating_add_signed(delta).min(last);
    }

    fn select(&mut self, index: usize) {
        self.selected = index.min(self.matches.len().saturating_sub(1));
    }

    fn ensure_visible(&mut self, height: usize) {
        if self.matches.is_empty() || height == 0 {
            self.offset = 0;
            return;
        }
        let last = self.matches.len() - 1;
        self.selected = self.selected.min(last);
        if self.selected < self.offset {
            self.offset = self.selected;
        }
        if self.selected >= self.offset + height {
            self.offset = self.selected + 1 - height;
        }
        let max_offset = self.matches.len().saturating_sub(height);
        self.offset = self.offset.min(max_offset);
    }
}

fn filter(executable: &Path, items: &[OsString], query: &str) -> Result<Vec<usize>> {
    if query.is_empty() {
        return Ok((0..items.len()).collect());
    }
    let mut input = Vec::new();
    for item in items {
        input.extend_from_slice(item.as_bytes());
        input.push(0);
    }
    let mut child = Command::new(executable)
        .arg("__hfzf")
        .arg("--read0")
        .arg("--print0")
        .arg(format!("--query={query}"))
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .context("cannot start the built-in fuzzy filter")?;
    let mut stdin = child.stdin.take().context("missing filter stdin")?;
    let writer = std::thread::spawn(move || -> io::Result<()> {
        stdin.write_all(&input)?;
        stdin.flush()
    });
    let output = child
        .wait_with_output()
        .context("cannot run the built-in fuzzy filter")?;
    let written = writer
        .join()
        .map_err(|_| anyhow!("built-in fuzzy filter writer panicked"))?;
    if let Err(e) = written
        && e.kind() != io::ErrorKind::BrokenPipe
    {
        return Err(e.into());
    }
    match output.status.code() {
        Some(0) => {}
        Some(1) if output.stdout.is_empty() => return Ok(Vec::new()),
        Some(2) => bail!(
            "invalid picker query: {}",
            String::from_utf8_lossy(&output.stderr).trim()
        ),
        _ => bail!("built-in fuzzy filter failed ({})", output.status),
    }
    let mut positions = HashMap::with_capacity(items.len());
    for (index, item) in items.iter().enumerate() {
        positions.insert(item.as_bytes(), index);
    }
    let mut matches = Vec::new();
    for line in output.stdout.split(|&byte| byte == 0) {
        if line.is_empty() {
            continue;
        }
        let Some(&index) = positions.get(line) else {
            bail!(
                "unexpected line from the built-in fuzzy filter: {}",
                String::from_utf8_lossy(line)
            );
        };
        matches.push(index);
    }
    Ok(matches)
}

/// Draws `rows` lines from the cursor's line down, then returns the cursor to the first one.
fn render(frame: &mut Vec<u8>, state: &State, rows: usize, cols: usize, list_height: usize) {
    frame.clear();
    frame.extend_from_slice(b"\x1b[?25l");
    let prompt_width = cols.saturating_sub(3);
    let query = display_text(state.query.as_bytes(), prompt_width, true);
    frame.extend_from_slice(b"\r\x1b[2K\x1b[1m>\x1b[0m ");
    frame.extend_from_slice(query.as_bytes());

    for row in 0..list_height {
        let index = state.offset + row;
        frame.extend_from_slice(b"\r\n\x1b[2K");
        let Some(&item_index) = state.matches.get(index) else {
            // Clear rows that may have held matches in the previous frame.
            continue;
        };
        let item = &state.items[item_index];
        let text = display_text(item.as_bytes(), cols.saturating_sub(2), false);
        if index == state.selected {
            frame.extend_from_slice(b"\x1b[7m> ");
            frame.extend_from_slice(text.as_bytes());
            frame.extend_from_slice(b"\x1b[0m");
        } else {
            frame.extend_from_slice(b"  ");
            frame.extend_from_slice(text.as_bytes());
        }
    }

    if rows >= 2 {
        let status = if state.matches.is_empty() {
            format!("0/{} no match", state.items.len())
        } else {
            format!("{}/{}", state.matches.len(), state.items.len())
        };
        frame.extend_from_slice(b"\r\n\x1b[2K\x1b[2m");
        frame.extend_from_slice(display_text(status.as_bytes(), cols, false).as_bytes());
        frame.extend_from_slice(b"\x1b[0m");
    }

    let cursor = (3 + query.chars().count()).min(cols.max(1));
    if rows >= 2 {
        frame.extend_from_slice(format!("\x1b[{}A", rows - 1).as_bytes());
    }
    frame.extend_from_slice(format!("\x1b[{cursor}G\x1b[?25h").as_bytes());
}

fn display_text(bytes: &[u8], max_chars: usize, tail: bool) -> String {
    let text: String = String::from_utf8_lossy(bytes)
        .chars()
        .map(|c| if c.is_control() { '?' } else { c })
        .collect();
    let count = text.chars().count();
    if count <= max_chars {
        return text;
    }
    if max_chars == 0 {
        return String::new();
    }
    if tail {
        text.chars().skip(count - max_chars).collect()
    } else {
        text.chars().take(max_chars).collect()
    }
}

struct Terminal {
    tty: File,
    original: libc::termios,
}

impl Terminal {
    fn open() -> Result<Self> {
        let tty = OpenOptions::new()
            .read(true)
            .write(true)
            .open("/dev/tty")
            .context("cannot open /dev/tty")?;
        let fd = tty.as_raw_fd();
        // SAFETY: fd is an open terminal descriptor and the buffer is writable.
        let mut original = unsafe { std::mem::zeroed::<libc::termios>() };
        // SAFETY: fd is valid and original points to a valid termios structure.
        if unsafe { libc::tcgetattr(fd, &mut original) } != 0 {
            return Err(io::Error::last_os_error()).context("cannot read terminal settings");
        }
        let mut raw = original;
        // SAFETY: raw is a valid termios structure.
        unsafe { libc::cfmakeraw(&mut raw) };
        raw.c_oflag |= libc::OPOST;
        // SAFETY: fd is valid and raw is a valid termios structure.
        if unsafe { libc::tcsetattr(fd, libc::TCSANOW, &raw) } != 0 {
            return Err(io::Error::last_os_error()).context("cannot enable raw terminal mode");
        }
        let mut terminal = Self { tty, original };
        terminal.write(ENTER_SCREEN)?;
        Ok(terminal)
    }

    fn write(&mut self, bytes: &[u8]) -> Result<()> {
        self.tty.write_all(bytes)?;
        self.tty.flush()?;
        Ok(())
    }

    fn size(&self) -> (usize, usize) {
        // SAFETY: an all-zero winsize is valid for ioctl to fill in.
        let mut size = unsafe { std::mem::zeroed::<libc::winsize>() };
        // SAFETY: fd is valid and size points to a writable winsize structure.
        let ok = unsafe { libc::ioctl(self.tty.as_raw_fd(), libc::TIOCGWINSZ, &mut size) } == 0;
        let rows = if ok && size.ws_row > 0 {
            usize::from(size.ws_row)
        } else {
            24
        };
        let cols = if ok && size.ws_col > 0 {
            usize::from(size.ws_col)
        } else {
            80
        };
        (rows, cols)
    }

    fn read_byte(&mut self) -> io::Result<u8> {
        let mut byte = [0u8; 1];
        self.tty.read_exact(&mut byte)?;
        Ok(byte[0])
    }

    fn has_input(&self, timeout_ms: i32) -> bool {
        let fd = self.tty.as_raw_fd();
        if fd < 0 || fd as usize >= libc::FD_SETSIZE {
            return false;
        }
        let mut set: libc::fd_set = unsafe { std::mem::zeroed() };
        // SAFETY: `set` is initialized and `fd` is a valid descriptor below FD_SETSIZE.
        unsafe {
            libc::FD_ZERO(&mut set);
            libc::FD_SET(fd, &mut set);
        }
        let mut timeout = libc::timeval {
            tv_sec: libc::time_t::from(timeout_ms / 1000),
            tv_usec: libc::suseconds_t::from(timeout_ms % 1000) * 1000,
        };
        // SAFETY: all pointers refer to valid, initialized values.
        unsafe {
            libc::select(
                fd + 1,
                &mut set,
                std::ptr::null_mut(),
                std::ptr::null_mut(),
                &mut timeout,
            ) > 0
        }
    }
}

impl Drop for Terminal {
    fn drop(&mut self) {
        let _ = self.tty.write_all(LEAVE_SCREEN);
        let _ = self.tty.flush();
        // SAFETY: original is the termios read from this same descriptor.
        unsafe { libc::tcsetattr(self.tty.as_raw_fd(), libc::TCSANOW, &self.original) };
    }
}

enum Key {
    Char(char),
    Backspace,
    DeleteWord,
    Clear,
    Up,
    Down,
    PageUp,
    PageDown,
    Home,
    End,
    Enter,
    Cancel,
    Ignore,
}

fn read_key(terminal: &mut Terminal) -> Result<Key> {
    let byte = terminal.read_byte().context("cannot read terminal input")?;
    let key = match byte {
        b'\r' => Key::Enter,
        3 | 7 => Key::Cancel,
        127 | 8 => Key::Backspace,
        21 => Key::Clear,
        23 => Key::DeleteWord,
        10 | 14 | b'\t' => Key::Down,
        11 | 16 => Key::Up,
        0x1b => read_escape(terminal)?,
        0x00..=0x1f => Key::Ignore,
        0x20..=0x7e => Key::Char(char::from(byte)),
        _ => read_utf8(terminal, byte)?,
    };
    Ok(key)
}

fn read_utf8(terminal: &mut Terminal, first: u8) -> Result<Key> {
    let length = match first {
        0xc0..=0xdf => 2,
        0xe0..=0xef => 3,
        0xf0..=0xf7 => 4,
        _ => return Ok(Key::Ignore),
    };
    let mut bytes = [0u8; 4];
    bytes[0] = first;
    for slot in bytes.iter_mut().take(length).skip(1) {
        *slot = terminal.read_byte().context("cannot read terminal input")?;
    }
    let character = std::str::from_utf8(&bytes[..length])
        .ok()
        .and_then(|text| text.chars().next())
        .filter(|c| !c.is_control());
    Ok(character.map_or(Key::Ignore, Key::Char))
}

fn read_escape(terminal: &mut Terminal) -> Result<Key> {
    if !terminal.has_input(25) {
        return Ok(Key::Cancel);
    }
    match terminal.read_byte()? {
        b'[' => {
            let mut parameters = Vec::new();
            loop {
                let byte = terminal.read_byte()?;
                if (0x40..=0x7e).contains(&byte) {
                    return Ok(match (byte, parameters.as_slice()) {
                        (b'A', _) => Key::Up,
                        (b'B', _) => Key::Down,
                        (b'H', _) => Key::Home,
                        (b'F', _) => Key::End,
                        (b'~', b"5") => Key::PageUp,
                        (b'~', b"6") => Key::PageDown,
                        (b'~', b"1" | b"7") => Key::Home,
                        (b'~', b"4" | b"8") => Key::End,
                        _ => Key::Ignore,
                    });
                }
                parameters.push(byte);
                if parameters.len() > 32 {
                    return Ok(Key::Ignore);
                }
            }
        }
        b'O' => Ok(match terminal.read_byte()? {
            b'A' => Key::Up,
            b'B' => Key::Down,
            b'H' => Key::Home,
            b'F' => Key::End,
            _ => Key::Ignore,
        }),
        _ => Ok(Key::Ignore),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn state(count: usize) -> State {
        let items = (0..count)
            .map(|i| OsString::from(format!("repo-{i}")))
            .collect();
        State::new(items, String::new())
    }

    #[test]
    fn moves_and_clamps_selection() {
        let mut state = state(3);
        state.move_by(1);
        assert_eq!(state.selected, 1);
        state.move_by(100);
        assert_eq!(state.selected, 2);
        state.move_by(-100);
        assert_eq!(state.selected, 0);
        state.select(usize::MAX);
        assert_eq!(state.selected, 2);
    }

    #[test]
    fn scrolling_keeps_selection_visible() {
        let mut state = state(10);
        state.ensure_visible(3);
        assert_eq!(state.offset, 0);
        state.move_by(4);
        state.ensure_visible(3);
        assert_eq!((state.selected, state.offset), (4, 2));
        state.move_by(-4);
        state.ensure_visible(3);
        assert_eq!((state.selected, state.offset), (0, 0));
        state.move_by(9);
        state.ensure_visible(3);
        assert_eq!((state.selected, state.offset), (9, 7));
    }

    #[test]
    fn filters_reset_selection_and_offset() {
        let mut state = state(5);
        state.move_by(3);
        state.offset = 2;
        state.set_matches(vec![4, 1]);
        assert_eq!((state.selected, state.offset), (0, 0));
        assert_eq!(state.selected_item(), Some(4));
        state.set_matches(Vec::new());
        assert_eq!(state.selected_item(), None);
    }

    #[test]
    fn edits_the_query() {
        let mut state = state(0);
        state.push_char('f');
        state.push_char('o');
        state.push_char('o');
        assert_eq!(state.query, "foo");
        assert!(state.backspace());
        assert_eq!(state.query, "fo");
        assert!(state.clear());
        assert!(!state.clear());
        for text in ["foo bar ", "foo bar", "foo"] {
            state.query = text.to_owned();
            assert!(state.delete_word());
            assert_eq!(
                state.query,
                if text.starts_with("foo bar") {
                    "foo "
                } else {
                    ""
                }
            );
        }
        state.query = "  ".to_owned();
        assert!(state.delete_word());
        assert_eq!(state.query, "");
        assert!(!state.delete_word());
    }

    #[test]
    fn clears_candidate_rows_when_matches_disappear() {
        let mut state = state(3);
        let mut frame = Vec::new();
        render(&mut frame, &state, 5, 80, 3);
        assert!(String::from_utf8_lossy(&frame).contains("repo-2"));

        state.set_matches(vec![0]);
        render(&mut frame, &state, 5, 80, 3);
        assert!(
            String::from_utf8_lossy(&frame).contains("repo-0\x1b[0m\r\n\x1b[2K\r\n\x1b[2K\r\n")
        );

        state.set_matches(vec![]);
        render(&mut frame, &state, 5, 80, 3);
        assert!(
            String::from_utf8_lossy(&frame)
                .contains("\x1b[0m \r\n\x1b[2K\r\n\x1b[2K\r\n\x1b[2K\r\n")
        );
    }

    #[test]
    fn truncates_and_sanitizes_display_text() {
        assert_eq!(display_text(b"a\x1b[b", 10, false), "a?[b");
        assert_eq!(display_text("héllo".as_bytes(), 3, false), "hél");
        assert_eq!(display_text("héllo".as_bytes(), 3, true), "llo");
        assert_eq!(display_text(b"anything", 0, false), "");
    }
}
