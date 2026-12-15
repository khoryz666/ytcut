//! A one-line text field: the cursor, editing keys and paste.

use crate::keys::{Key, KeyPress};

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct TextField {
    pub text: String,
    /// Byte offset of the cursor in `text`.
    pub cursor: usize,
}

impl TextField {
    pub fn new(text: &str) -> Self {
        TextField {
            text: text.to_string(),
            cursor: text.len(),
        }
    }

    pub fn clear(&mut self) {
        self.text.clear();
        self.cursor = 0;
    }

    fn prev_boundary(&self) -> usize {
        self.text[..self.cursor]
            .char_indices()
            .next_back()
            .map_or(0, |(i, _)| i)
    }

    fn next_boundary(&self) -> usize {
        self.text[self.cursor..]
            .chars()
            .next()
            .map_or(self.cursor, |c| self.cursor + c.len_utf8())
    }

    /// Handle an editing key. Returns false for keys a field does not use,
    /// such as Enter, Esc and Tab, so that the caller can act on them.
    pub fn key(&mut self, p: KeyPress) -> bool {
        match p.key {
            Key::Char(c) if p.ctrl => match c {
                'u' => {
                    self.text.replace_range(..self.cursor, "");
                    self.cursor = 0;
                }
                'w' => {
                    let before = &self.text[..self.cursor];
                    let trimmed = before.trim_end_matches(' ');
                    let start = trimmed.rfind(' ').map_or(0, |i| i + 1);
                    self.text.replace_range(start..self.cursor, "");
                    self.cursor = start;
                }
                'a' => self.cursor = 0,
                'e' => self.cursor = self.text.len(),
                _ => return false,
            },
            Key::Char(c) if !p.alt => self.insert(&c.to_string()),
            Key::Backspace => {
                let start = self.prev_boundary();
                self.text.replace_range(start..self.cursor, "");
                self.cursor = start;
            }
            Key::Delete => {
                let end = self.next_boundary();
                self.text.replace_range(self.cursor..end, "");
            }
            Key::Left => self.cursor = self.prev_boundary(),
            Key::Right => self.cursor = self.next_boundary(),
            Key::Home => self.cursor = 0,
            Key::End => self.cursor = self.text.len(),
            _ => return false,
        }
        true
    }

    /// Insert text at the cursor. Line breaks become spaces, because every
    /// field is one line.
    pub fn insert(&mut self, s: &str) {
        let clean: String = s
            .trim_matches(|c| c == '\n' || c == '\r')
            .chars()
            .map(|c| {
                if c == '\n' || c == '\r' || c == '\t' {
                    ' '
                } else {
                    c
                }
            })
            .filter(|c| !c.is_control())
            .collect();
        self.text.insert_str(self.cursor, &clean);
        self.cursor += clean.len();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn editing() {
        let mut f = TextField::new("hello world");
        f.key(KeyPress::ctrl('w'));
        assert_eq!(f.text, "hello ");
        f.key(KeyPress::plain(Key::Home));
        f.key(KeyPress::ch('ä'));
        assert_eq!(f.text, "ähello ");
        f.key(KeyPress::plain(Key::Delete));
        assert_eq!(f.text, "äello ");
        f.key(KeyPress::plain(Key::Left));
        f.key(KeyPress::plain(Key::Backspace));
        assert_eq!(f.text, "äello ");
        f.key(KeyPress::plain(Key::End));
        f.insert("https://youtu.be/x\n");
        assert_eq!(f.text, "äello https://youtu.be/x");
        f.key(KeyPress::ctrl('u'));
        assert_eq!(f.text, "");
        for c in "jkhlq".chars() {
            assert!(f.key(KeyPress::ch(c)));
        }
        assert_eq!(f.text, "jkhlq");
        assert!(!f.key(KeyPress::plain(Key::Enter)));
    }
}
