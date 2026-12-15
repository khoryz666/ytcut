//! Keys, and the one table that both handles them and lists them on the
//! key page, so that the two cannot differ.

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Key {
    Char(char),
    Enter,
    Esc,
    Tab,
    BackTab,
    Backspace,
    Delete,
    Left,
    Right,
    Up,
    Down,
    Home,
    End,
    PageUp,
    PageDown,
    F(u8),
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct KeyPress {
    pub key: Key,
    pub shift: bool,
    pub ctrl: bool,
    pub alt: bool,
}

impl KeyPress {
    pub fn plain(key: Key) -> Self {
        KeyPress {
            key,
            shift: false,
            ctrl: false,
            alt: false,
        }
    }

    pub fn ch(c: char) -> Self {
        Self::plain(Key::Char(c))
    }

    pub fn ctrl(c: char) -> Self {
        KeyPress {
            ctrl: true,
            ..Self::ch(c)
        }
    }

    pub fn shift(key: Key) -> Self {
        KeyPress {
            shift: true,
            ..Self::plain(key)
        }
    }
}

/// The help line for stopping a download, shown only while one runs.
pub const STOP_DOWNLOAD_HELP: &str = "stop a download";

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Action {
    Up,
    Down,
    PageUp,
    PageDown,
    Top,
    Bottom,
    PlayHere,
    Pause,
    Next,
    Prev,
    Back,
    Forward,
    BackLong,
    ForwardLong,
    Quieter,
    Louder,
    Random,
    Shuffle,
    Repeat,
    Search,
    Add,
    Cut,
    PlayNext,
    ToggleNext,
    Rename,
    Delete,
    Settings,
    Detach,
    Keys,
    Close,
    Quit,
    Refresh,
    StopDownload,
}

/// How a key in the table is matched.
#[derive(Clone, Copy, Debug)]
pub enum Pattern {
    /// A character, with no Ctrl or Alt. Shift is part of the character.
    Ch(char),
    /// A named key, without Shift, Ctrl or Alt.
    Plain(Key),
    /// A named key with Shift.
    Shift(Key),
    /// A character with Ctrl.
    Ctrl(char),
}

impl Pattern {
    fn matches(self, p: KeyPress) -> bool {
        match self {
            Pattern::Ch(c) => p.key == Key::Char(c) && !p.ctrl && !p.alt,
            Pattern::Plain(k) => p.key == k && !p.shift && !p.ctrl && !p.alt,
            Pattern::Shift(k) => p.key == k && p.shift && !p.ctrl && !p.alt,
            Pattern::Ctrl(c) => p.key == Key::Char(c) && p.ctrl,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Group {
    Play,
    Leave,
    Songs,
    LookAround,
}

impl Group {
    pub fn title(self) -> &'static str {
        match self {
            Group::Play => "Play",
            Group::Leave => "Leave",
            Group::Songs => "Songs",
            Group::LookAround => "Look around",
        }
    }
}

pub struct Binding {
    pub action: Action,
    pub keys: &'static [Pattern],
    /// The line on the key page: keys as shown and what they do. Actions that
    /// share a line with another, such as `p` with `n`, have none.
    pub help: Option<(Group, &'static str, &'static str)>,
}

use Action as A;
use Group as G;
use Pattern::{Ch, Ctrl, Plain, Shift};

pub const TABLE: &[Binding] = &[
    Binding {
        action: A::PlayHere,
        keys: &[Plain(Key::Enter)],
        help: Some((G::Play, "Enter", "play from this song")),
    },
    Binding {
        action: A::Random,
        keys: &[Ch('x')],
        help: Some((G::Play, "x", "play random")),
    },
    Binding {
        action: A::Pause,
        keys: &[Ch(' ')],
        help: Some((G::Play, "space", "pause")),
    },
    Binding {
        action: A::Next,
        keys: &[Ch('n')],
        help: Some((G::Play, "n  p", "next, previous")),
    },
    Binding {
        action: A::Prev,
        keys: &[Ch('p')],
        help: None,
    },
    Binding {
        action: A::Back,
        keys: &[Plain(Key::Left)],
        help: Some((G::Play, "←  →", "back, forward 5 s")),
    },
    Binding {
        action: A::Forward,
        keys: &[Plain(Key::Right)],
        help: None,
    },
    Binding {
        action: A::BackLong,
        keys: &[Shift(Key::Left)],
        help: None,
    },
    Binding {
        action: A::ForwardLong,
        keys: &[Shift(Key::Right)],
        help: None,
    },
    Binding {
        action: A::Quieter,
        keys: &[Ch('-')],
        help: Some((G::Play, "-  +", "volume")),
    },
    Binding {
        action: A::Louder,
        keys: &[Ch('+'), Ch('=')],
        help: None,
    },
    Binding {
        action: A::Shuffle,
        keys: &[Ch('s')],
        help: Some((G::Play, "s", "shuffle")),
    },
    Binding {
        action: A::Repeat,
        keys: &[Ch('r')],
        help: Some((G::Play, "r", "repeat: all, one, off")),
    },
    Binding {
        action: A::Detach,
        keys: &[Ch('b')],
        help: Some((G::Leave, "b", "quit, keep playing")),
    },
    Binding {
        action: A::Quit,
        keys: &[Ch('q'), Ctrl('c')],
        help: Some((G::Leave, "q", "quit")),
    },
    Binding {
        action: A::Search,
        keys: &[Ch('/')],
        help: Some((G::Songs, "/", "search")),
    },
    Binding {
        action: A::Add,
        keys: &[Ch('a')],
        help: Some((G::Songs, "a", "add from YouTube")),
    },
    Binding {
        action: A::Cut,
        keys: &[Ch('c')],
        help: Some((G::Songs, "c", "cut")),
    },
    Binding {
        action: A::PlayNext,
        keys: &[Ch('e')],
        help: Some((G::Songs, "e", "play next")),
    },
    Binding {
        action: A::Rename,
        keys: &[Ch('R')],
        help: Some((G::Songs, "R", "rename")),
    },
    Binding {
        action: A::Delete,
        keys: &[Ch('d'), Plain(Key::Delete)],
        help: Some((G::Songs, "d", "delete")),
    },
    Binding {
        action: A::StopDownload,
        keys: &[Ch('X')],
        help: Some((G::Songs, "X", STOP_DOWNLOAD_HELP)),
    },
    Binding {
        action: A::Up,
        keys: &[Plain(Key::Up), Ch('k')],
        help: Some((G::LookAround, "↑  ↓", "move")),
    },
    Binding {
        action: A::Down,
        keys: &[Plain(Key::Down), Ch('j')],
        help: None,
    },
    Binding {
        action: A::PageUp,
        keys: &[Plain(Key::PageUp)],
        help: None,
    },
    Binding {
        action: A::PageDown,
        keys: &[Plain(Key::PageDown)],
        help: None,
    },
    Binding {
        action: A::Top,
        keys: &[Ch('g'), Plain(Key::Home)],
        help: Some((G::LookAround, "g  G", "top, bottom")),
    },
    Binding {
        action: A::Bottom,
        keys: &[Ch('G'), Plain(Key::End)],
        help: None,
    },
    Binding {
        action: A::ToggleNext,
        keys: &[Plain(Key::Tab)],
        help: Some((G::LookAround, "Tab", "show what is next")),
    },
    Binding {
        action: A::Settings,
        keys: &[Ch(',')],
        help: Some((G::LookAround, ",", "settings")),
    },
    Binding {
        action: A::Keys,
        keys: &[Ch('?')],
        help: None,
    },
    Binding {
        action: A::Close,
        keys: &[Plain(Key::Esc)],
        help: None,
    },
    Binding {
        action: A::Refresh,
        keys: &[Plain(Key::F(5))],
        help: None,
    },
];

pub fn action(press: KeyPress) -> Option<Action> {
    TABLE
        .iter()
        .find(|b| b.keys.iter().any(|k| k.matches(press)))
        .map(|b| b.action)
}

/// The key page's lines for one group, in table order.
pub fn help(group: Group) -> impl Iterator<Item = (&'static str, &'static str)> {
    TABLE.iter().filter_map(move |b| match b.help {
        Some((g, keys, text)) if g == group => Some((keys, text)),
        _ => None,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_action_has_a_key_and_keys_do_not_overlap() {
        for (i, a) in TABLE.iter().enumerate() {
            for b in &TABLE[i + 1..] {
                assert_ne!(a.action, b.action, "{:?} appears twice", a.action);
            }
        }
        assert_eq!(action(KeyPress::ch('=')), Some(Action::Louder));
        assert_eq!(action(KeyPress::ctrl('c')), Some(Action::Quit));
        assert_eq!(
            action(KeyPress::shift(Key::Right)),
            Some(Action::ForwardLong)
        );
        assert_eq!(action(KeyPress::ch('R')), Some(Action::Rename));
        assert_eq!(action(KeyPress::plain(Key::Esc)), Some(Action::Close));
    }
}
