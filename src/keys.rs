//! Prefix-key state machine (default prefix `Ctrl-b`, like tmux) and encoding of
//! keys forwarded to a pane's PTY.

use crossterm::event::{KeyCode, KeyEvent, KeyModifiers};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Command {
    SplitLeftRight,
    SplitTopBottom,
    NewWindow,
    NextWindow,
    PrevWindow,
    SelectWindow(usize),
    NextPane,
    KillPane,
    Quit,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Input {
    /// Send this key to the focused pane.
    Forward(KeyEvent),
    /// Run an application command.
    Command(Command),
    /// Consumed by the prefix machinery; nothing to do.
    Ignore,
}

#[derive(Debug, Default)]
pub struct Keymap {
    prefix_pending: bool,
}

fn is_prefix(key: &KeyEvent) -> bool {
    key.code == KeyCode::Char('b') && key.modifiers.contains(KeyModifiers::CONTROL)
}

impl Keymap {
    pub fn prefix_pending(&self) -> bool {
        self.prefix_pending
    }

    pub fn feed(&mut self, key: KeyEvent) -> Input {
        if !self.prefix_pending {
            if is_prefix(&key) {
                self.prefix_pending = true;
                return Input::Ignore;
            }
            return Input::Forward(key);
        }

        self.prefix_pending = false;
        if is_prefix(&key) {
            // Prefix pressed twice: send a literal Ctrl-b to the pane.
            return Input::Forward(key);
        }
        match lookup(key.code) {
            Some(cmd) => Input::Command(cmd),
            None => Input::Ignore,
        }
    }
}

fn lookup(code: KeyCode) -> Option<Command> {
    Some(match code {
        KeyCode::Char('%') => Command::SplitLeftRight,
        KeyCode::Char('"') => Command::SplitTopBottom,
        KeyCode::Char('c') => Command::NewWindow,
        KeyCode::Char('n') => Command::NextWindow,
        KeyCode::Char('p') => Command::PrevWindow,
        KeyCode::Char('o') => Command::NextPane,
        KeyCode::Char('x') => Command::KillPane,
        KeyCode::Char('d') => Command::Quit,
        KeyCode::Char(c @ '0'..='9') => Command::SelectWindow(c as usize - '0' as usize),
        _ => return None,
    })
}

/// Bytes to write to a PTY for a key press. Empty when the key has no encoding.
pub fn encode_key(key: KeyEvent) -> Vec<u8> {
    let ctrl = key.modifiers.contains(KeyModifiers::CONTROL);
    let alt = key.modifiers.contains(KeyModifiers::ALT);

    let body: Vec<u8> = match key.code {
        KeyCode::Char(c) if ctrl && c.is_ascii() && (c.to_ascii_uppercase() as u8) >= b'@'
            && (c.to_ascii_uppercase() as u8) <= b'_' =>
        {
            vec![(c.to_ascii_uppercase() as u8) & 0x1f]
        }
        KeyCode::Char(c) => c.to_string().into_bytes(),
        KeyCode::Enter => b"\r".to_vec(),
        KeyCode::Tab => b"\t".to_vec(),
        KeyCode::BackTab => b"\x1b[Z".to_vec(),
        KeyCode::Backspace => vec![0x7f],
        KeyCode::Esc => vec![0x1b],
        KeyCode::Up => b"\x1b[A".to_vec(),
        KeyCode::Down => b"\x1b[B".to_vec(),
        KeyCode::Right => b"\x1b[C".to_vec(),
        KeyCode::Left => b"\x1b[D".to_vec(),
        KeyCode::Home => b"\x1b[H".to_vec(),
        KeyCode::End => b"\x1b[F".to_vec(),
        KeyCode::Insert => b"\x1b[2~".to_vec(),
        KeyCode::Delete => b"\x1b[3~".to_vec(),
        KeyCode::PageUp => b"\x1b[5~".to_vec(),
        KeyCode::PageDown => b"\x1b[6~".to_vec(),
        KeyCode::F(1) => b"\x1bOP".to_vec(),
        KeyCode::F(2) => b"\x1bOQ".to_vec(),
        KeyCode::F(3) => b"\x1bOR".to_vec(),
        KeyCode::F(4) => b"\x1bOS".to_vec(),
        _ => return Vec::new(),
    };

    if alt && !body.is_empty() {
        let mut out = Vec::with_capacity(body.len() + 1);
        out.push(0x1b);
        out.extend(body);
        out
    } else {
        body
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn key(code: KeyCode) -> KeyEvent {
        KeyEvent::new(code, KeyModifiers::NONE)
    }

    fn ctrl(c: char) -> KeyEvent {
        KeyEvent::new(KeyCode::Char(c), KeyModifiers::CONTROL)
    }

    #[test]
    fn plain_keys_are_forwarded() {
        let mut km = Keymap::default();
        assert_eq!(km.feed(key(KeyCode::Char('a'))), Input::Forward(key(KeyCode::Char('a'))));
    }

    #[test]
    fn prefix_then_command_runs_command() {
        let mut km = Keymap::default();
        assert_eq!(km.feed(ctrl('b')), Input::Ignore);
        assert!(km.prefix_pending());
        assert_eq!(km.feed(key(KeyCode::Char('%'))), Input::Command(Command::SplitLeftRight));
        assert!(!km.prefix_pending());
    }

    #[test]
    fn all_default_bindings_map_to_commands() {
        let cases = [
            ('"', Command::SplitTopBottom),
            ('c', Command::NewWindow),
            ('n', Command::NextWindow),
            ('p', Command::PrevWindow),
            ('o', Command::NextPane),
            ('x', Command::KillPane),
            ('d', Command::Quit),
            ('3', Command::SelectWindow(3)),
        ];
        for (ch, expected) in cases {
            let mut km = Keymap::default();
            km.feed(ctrl('b'));
            assert_eq!(km.feed(key(KeyCode::Char(ch))), Input::Command(expected), "key {ch}");
        }
    }

    #[test]
    fn prefix_twice_sends_literal_prefix() {
        let mut km = Keymap::default();
        km.feed(ctrl('b'));
        assert_eq!(km.feed(ctrl('b')), Input::Forward(ctrl('b')));
    }

    #[test]
    fn unknown_key_after_prefix_is_ignored_and_clears_state() {
        let mut km = Keymap::default();
        km.feed(ctrl('b'));
        assert_eq!(km.feed(key(KeyCode::Char('z'))), Input::Ignore);
        assert!(!km.prefix_pending());
    }

    #[test]
    fn ctrl_letters_encode_as_control_bytes() {
        assert_eq!(encode_key(ctrl('c')), vec![0x03]);
        assert_eq!(encode_key(ctrl('A')), vec![0x01]);
    }

    #[test]
    fn special_keys_encode_as_terminal_sequences() {
        assert_eq!(encode_key(key(KeyCode::Enter)), b"\r".to_vec());
        assert_eq!(encode_key(key(KeyCode::Backspace)), vec![0x7f]);
        assert_eq!(encode_key(key(KeyCode::Up)), b"\x1b[A".to_vec());
        assert_eq!(encode_key(key(KeyCode::F(5))), Vec::<u8>::new());
    }

    #[test]
    fn alt_prefixes_escape() {
        let alt_x = KeyEvent::new(KeyCode::Char('x'), KeyModifiers::ALT);
        assert_eq!(encode_key(alt_x), b"\x1bx".to_vec());
    }

    #[test]
    fn utf8_chars_encode_fully() {
        assert_eq!(encode_key(key(KeyCode::Char('ş'))), "ş".as_bytes().to_vec());
    }
}
