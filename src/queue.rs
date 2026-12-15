//! What plays next: the order of songs, shuffle, repeat and history.
//!
//! Songs are referred to by id only, so this module knows nothing about
//! files or audio. Randomness comes from a seed passed in from outside.

use std::collections::VecDeque;

pub type Id = u32;

/// A small, seedable random number generator (SplitMix64).
#[derive(Clone, Debug)]
pub struct Rng(u64);

impl Rng {
    pub fn new(seed: u64) -> Self {
        Rng(seed)
    }

    pub fn next_u64(&mut self) -> u64 {
        self.0 = self.0.wrapping_add(0x9E37_79B9_7F4A_7C15);
        let mut z = self.0;
        z = (z ^ (z >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
        z = (z ^ (z >> 27)).wrapping_mul(0x94D0_49BB_1331_11EB);
        z ^ (z >> 31)
    }

    /// A uniform number below `n`, without modulo bias.
    pub fn below(&mut self, n: usize) -> usize {
        let n = n as u64;
        let zone = u64::MAX - u64::MAX % n;
        loop {
            let v = self.next_u64();
            if v < zone {
                return (v % n) as usize;
            }
        }
    }

    /// Fisher-Yates.
    pub fn shuffle<T>(&mut self, items: &mut [T]) {
        for i in (1..items.len()).rev() {
            let j = self.below(i + 1);
            items.swap(i, j);
        }
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Repeat {
    Off,
    #[default]
    All,
    One,
}

impl Repeat {
    /// The order the `r` key goes through: all, one, off.
    pub fn cycle(self) -> Repeat {
        match self {
            Repeat::All => Repeat::One,
            Repeat::One => Repeat::Off,
            Repeat::Off => Repeat::All,
        }
    }

    pub fn name(self) -> &'static str {
        match self {
            Repeat::Off => "off",
            Repeat::All => "all",
            Repeat::One => "one",
        }
    }

    pub fn from_name(name: &str) -> Repeat {
        match name {
            "off" => Repeat::Off,
            "one" => Repeat::One,
            _ => Repeat::All,
        }
    }
}

/// A song that played, and where it stood in the round's order.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct Entry {
    id: Id,
    at: Option<usize>,
}

/// What `p` should do.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Back {
    Restart,
    Play(Id),
}

/// Where an upcoming song comes from.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Source {
    /// Left behind by going back with `p`.
    Forward(usize),
    /// Added with `e`.
    Added(usize),
    /// The rest of this round.
    Order(usize),
}

#[derive(Clone, Debug)]
pub struct Queue {
    /// The list play started from, in list order.
    base: Vec<Id>,
    /// This round's order: `base`, shuffled when shuffle is on.
    order: Vec<Id>,
    /// How far through `order` this round has come.
    pos: usize,
    current: Option<Entry>,
    added: VecDeque<Id>,
    back: Vec<Entry>,
    forward: Vec<Entry>,
    /// Repeat was off and the last song has ended.
    finished: bool,
    /// `order[pos]` has not played yet, because the song before it was removed.
    pending: bool,
    pub shuffle: bool,
    pub repeat: Repeat,
    rng: Rng,
}

/// A queue as plain data, so that another player can carry on with it.
/// Songs are `T`: ids here, file paths when handed between players.
#[derive(Clone, Debug, PartialEq)]
pub struct Snapshot<T> {
    pub base: Vec<T>,
    pub order: Vec<T>,
    pub pos: usize,
    /// A song and where it stood in `order`.
    pub current: Option<(T, Option<usize>)>,
    pub added: Vec<T>,
    pub back: Vec<(T, Option<usize>)>,
    pub forward: Vec<(T, Option<usize>)>,
    pub finished: bool,
    pub pending: bool,
    pub shuffle: bool,
    pub repeat: Repeat,
}

impl<T> Snapshot<T> {
    /// The same queue with every song changed by `f`.
    pub fn map<U>(self, mut f: impl FnMut(T) -> U) -> Snapshot<U> {
        let mut entry = |(t, at): (T, Option<usize>)| (f(t), at);
        let current = self.current.map(&mut entry);
        let back = self.back.into_iter().map(&mut entry).collect();
        let forward = self.forward.into_iter().map(&mut entry).collect();
        Snapshot {
            base: self.base.into_iter().map(&mut f).collect(),
            order: self.order.into_iter().map(&mut f).collect(),
            added: self.added.into_iter().map(&mut f).collect(),
            current,
            back,
            forward,
            pos: self.pos,
            finished: self.finished,
            pending: self.pending,
            shuffle: self.shuffle,
            repeat: self.repeat,
        }
    }
}

impl Queue {
    pub fn new(seed: u64) -> Self {
        Queue {
            base: Vec::new(),
            order: Vec::new(),
            pos: 0,
            current: None,
            added: VecDeque::new(),
            back: Vec::new(),
            forward: Vec::new(),
            finished: false,
            pending: false,
            shuffle: false,
            repeat: Repeat::All,
            rng: Rng::new(seed),
        }
    }

    pub fn current(&self) -> Option<Id> {
        self.current.map(|e| e.id)
    }

    pub fn snapshot(&self) -> Snapshot<Id> {
        let entry = |e: &Entry| (e.id, e.at);
        Snapshot {
            base: self.base.clone(),
            order: self.order.clone(),
            pos: self.pos,
            current: self.current.as_ref().map(entry),
            added: self.added.iter().copied().collect(),
            back: self.back.iter().map(entry).collect(),
            forward: self.forward.iter().map(entry).collect(),
            finished: self.finished,
            pending: self.pending,
            shuffle: self.shuffle,
            repeat: self.repeat,
        }
    }

    /// Carry on with a queue from `snapshot`. Positions outside the order
    /// are dropped rather than trusted.
    pub fn restore(&mut self, s: Snapshot<Id>) {
        let n = s.order.len();
        let entry = |(id, at): (Id, Option<usize>)| Entry {
            id,
            at: at.filter(|&a| a < n),
        };
        self.base = s.base;
        self.order = s.order;
        self.pos = s.pos.min(n);
        self.current = s.current.map(entry);
        self.added = s.added.into();
        self.back = s.back.into_iter().map(entry).collect();
        self.forward = s.forward.into_iter().map(entry).collect();
        self.finished = s.finished;
        self.pending = s.pending;
        self.shuffle = s.shuffle;
        self.repeat = s.repeat;
    }

    pub fn is_finished(&self) -> bool {
        self.finished
    }

    fn leave_current(&mut self) {
        if let Some(e) = self.current.take() {
            if self.back.last() != Some(&e) {
                self.back.push(e);
            }
        }
    }

    /// Positions saved in the history belong to an order that was replaced.
    fn forget_positions(&mut self) {
        for e in self.back.iter_mut().chain(self.forward.iter_mut()) {
            e.at = None;
        }
    }

    fn set(&mut self, id: Id, at: Option<usize>) -> Id {
        self.current = Some(Entry { id, at });
        if let Some(at) = at {
            self.pos = at;
            self.pending = false;
        }
        self.finished = false;
        id
    }

    /// Play `list[index]`, then continue through `list`.
    pub fn start(&mut self, list: Vec<Id>, index: usize) -> Option<Id> {
        let id = *list.get(index)?;
        self.leave_current();
        self.forget_positions();
        self.forward.clear();
        self.base = list;
        if self.shuffle {
            let mut rest: Vec<Id> = self.base.iter().copied().filter(|&s| s != id).collect();
            self.rng.shuffle(&mut rest);
            self.order = std::iter::once(id).chain(rest).collect();
            Some(self.set(id, Some(0)))
        } else {
            self.order = self.base.clone();
            Some(self.set(id, Some(index)))
        }
    }

    /// Play `order` as this round, exactly in that order. Tests use it to
    /// set up a known shuffle.
    #[cfg(test)]
    pub(crate) fn play_in_order(&mut self, order: Vec<Id>) {
        self.base = order.clone();
        self.order = order;
        if let Some(&id) = self.order.first() {
            self.set(id, Some(0));
        }
    }

    /// Shuffle the whole list and start at once.
    pub fn random(&mut self, all: Vec<Id>) -> Option<Id> {
        self.leave_current();
        self.forget_positions();
        self.forward.clear();
        self.shuffle = true;
        self.base = all;
        self.order = self.base.clone();
        self.rng.shuffle(&mut self.order);
        let id = *self.order.first()?;
        Some(self.set(id, Some(0)))
    }

    fn new_round(&mut self) -> Option<Id> {
        let last = self.current();
        self.leave_current();
        self.forget_positions();
        self.order = self.base.clone();
        if self.shuffle {
            self.rng.shuffle(&mut self.order);
            if self.order.len() > 1 && self.order.first().copied() == last {
                let j = 1 + self.rng.below(self.order.len() - 1);
                self.order.swap(0, j);
            }
        }
        let id = *self.order.first()?;
        Some(self.set(id, Some(0)))
    }

    /// Move on. `auto` is true when a song ended by itself; `n` is not auto.
    /// Returns the song to play, or `None` when playback should stop.
    pub fn advance(&mut self, auto: bool) -> Option<Id> {
        if auto && self.repeat == Repeat::One {
            if let Some(id) = self.current() {
                return Some(id);
            }
        }
        if let Some(id) = self.added.pop_front() {
            self.leave_current();
            return Some(self.set(id, None));
        }
        if let Some(e) = self.forward.pop() {
            self.leave_current();
            return Some(self.set(e.id, e.at));
        }
        if self.next_index() < self.order.len() && !self.finished {
            self.leave_current();
            let at = self.next_index();
            return Some(self.set(self.order[at], Some(at)));
        }
        if self.repeat == Repeat::Off {
            self.finished = true;
            return None;
        }
        self.new_round()
    }

    /// After repeat off ran out: start again from the beginning.
    pub fn restart(&mut self) -> Option<Id> {
        self.new_round()
    }

    /// `p`: restart the song when more than 3 s in, otherwise the previous one.
    pub fn back(&mut self, position: f64) -> Back {
        if position > 3.0 {
            return Back::Restart;
        }
        match self.back.pop() {
            Some(e) => {
                if let Some(cur) = self.current.take() {
                    self.forward.push(cur);
                }
                Back::Play(self.set(e.id, e.at))
            }
            None => Back::Restart,
        }
    }

    pub fn toggle_shuffle(&mut self) {
        self.shuffle = !self.shuffle;
        if self.shuffle {
            let start = self.next_index().min(self.order.len());
            let (rng, rest) = (&mut self.rng, &mut self.order[start..]);
            rng.shuffle(rest);
        } else {
            let anchor = self.order.get(self.pos).copied();
            self.order = self.base.clone();
            let find = |id: Option<Id>| id.and_then(|id| self.base.iter().position(|&s| s == id));
            let at = find(self.current()).or_else(|| find(anchor)).unwrap_or(0);
            self.pos = at;
            self.pending = false;
            if let Some(cur) = &mut self.current {
                if cur.at.is_some() {
                    cur.at = Some(at);
                }
            }
        }
        self.forget_positions();
    }

    /// `e`: play this song next, after other songs added the same way and
    /// before any song left behind with `p`.
    pub fn add_next(&mut self, id: Id) {
        self.added.push_back(id);
    }

    /// The songs that will play, in order, as far as this round goes.
    pub fn upcoming(&self) -> Vec<(Source, Id)> {
        let mut out = Vec::new();
        for (i, &id) in self.added.iter().enumerate() {
            out.push((Source::Added(i), id));
        }
        for (i, e) in self.forward.iter().enumerate().rev() {
            out.push((Source::Forward(i), e.id));
        }
        if !self.finished {
            // Songs left behind with `p` play from their own place in the
            // order, and the order carries on after the last of them.
            let from = self
                .forward
                .iter()
                .filter_map(|e| e.at.map(|at| at + 1))
                .fold(self.next_index(), usize::max);
            for (i, &id) in self.order.iter().enumerate().skip(from) {
                out.push((Source::Order(i), id));
            }
        }
        out
    }

    /// The song after this one, as the player shows it.
    pub fn then(&self) -> Option<Id> {
        if self.repeat == Repeat::One {
            return self.current();
        }
        self.upcoming().first().map(|&(_, id)| id).or_else(|| {
            (self.repeat == Repeat::All && !self.shuffle)
                .then(|| self.base.first().copied())
                .flatten()
        })
    }

    /// Play an upcoming song now. Songs before it in this round are skipped.
    pub fn jump(&mut self, source: Source) -> Option<Id> {
        match source {
            Source::Forward(i) => {
                if i >= self.forward.len() {
                    return None;
                }
                self.leave_current();
                let mut skipped = self.forward.split_off(i);
                let e = skipped.remove(0);
                self.back.extend(skipped.into_iter().rev());
                Some(self.set(e.id, e.at))
            }
            Source::Added(i) => {
                let id = self.added.remove(i)?;
                self.leave_current();
                Some(self.set(id, None))
            }
            Source::Order(i) => {
                let id = *self.order.get(i)?;
                self.leave_current();
                Some(self.set(id, Some(i)))
            }
        }
    }

    /// Take an upcoming song out of the queue.
    pub fn remove(&mut self, source: Source) {
        match source {
            Source::Forward(i) if i < self.forward.len() => {
                self.forward.remove(i);
            }
            Source::Added(i) => {
                self.added.remove(i);
            }
            Source::Order(i) if i >= self.next_index() && i < self.order.len() => {
                self.order.remove(i);
                let entries = self.back.iter_mut().chain(self.forward.iter_mut());
                for e in entries.chain(self.current.iter_mut()) {
                    e.at = match e.at {
                        Some(at) if at == i => None,
                        Some(at) if at > i => Some(at - 1),
                        other => other,
                    };
                }
            }
            _ => {}
        }
    }

    /// Forget a song everywhere, for example after it was deleted. Returns
    /// true when it was the current song; the caller then calls `advance`.
    pub fn forget(&mut self, id: Id) -> bool {
        self.retain(|s| s != id)
    }

    /// Keep only songs for which `keep` is true. Returns true when the
    /// current song was dropped; the caller then calls `advance`.
    pub fn retain(&mut self, keep: impl Fn(Id) -> bool) -> bool {
        let next = self.next_index();
        let removed_before = self.order[..next.min(self.order.len())]
            .iter()
            .filter(|&&s| !keep(s))
            .count();
        let anchor_dropped = !self.pending && self.order.get(self.pos).is_some_and(|&s| !keep(s));
        self.base.retain(|&s| keep(s));
        self.added.retain(|&s| keep(s));
        self.back.retain(|e| keep(e.id));
        self.forward.retain(|e| keep(e.id));
        self.order.retain(|&s| keep(s));
        self.forget_positions();
        let next = next - removed_before;
        if anchor_dropped || self.pending {
            self.pos = next;
            self.pending = true;
        } else {
            self.pos = next.saturating_sub(1);
        }
        match self.current {
            Some(e) if !keep(e.id) => {
                self.current = None;
                true
            }
            Some(e) => {
                let at = e.at.map(|_| self.pos);
                self.current = Some(Entry { id: e.id, at });
                false
            }
            None => false,
        }
    }

    /// The index in `order` that plays after the current song.
    fn next_index(&self) -> usize {
        if self.pending {
            self.pos
        } else {
            self.pos + 1
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::HashSet;

    fn ids(n: u32) -> Vec<Id> {
        (0..n).collect()
    }

    #[test]
    fn enter_continues_through_the_list() {
        let mut q = Queue::new(1);
        assert_eq!(q.start(ids(5), 2), Some(2));
        assert_eq!(q.advance(true), Some(3));
        assert_eq!(q.advance(true), Some(4));
        assert_eq!(q.advance(true), Some(0), "repeat all starts again");
    }

    #[test]
    fn repeat_off_stops_after_the_last_song_and_restart_begins_again() {
        let mut q = Queue::new(1);
        q.repeat = Repeat::Off;
        q.start(ids(3), 1);
        assert_eq!(q.advance(true), Some(2));
        assert_eq!(q.advance(true), None);
        assert!(q.is_finished());
        assert_eq!(q.restart(), Some(0));
    }

    #[test]
    fn repeat_one_repeats_but_n_moves_on() {
        let mut q = Queue::new(1);
        q.repeat = Repeat::One;
        q.start(ids(3), 0);
        assert_eq!(q.advance(true), Some(0));
        assert_eq!(q.advance(false), Some(1));
        assert_eq!(q.then(), Some(1));
    }

    #[test]
    fn random_plays_every_song_once_per_round() {
        for seed in 0..50 {
            let mut q = Queue::new(seed);
            let first = q.random(ids(20)).unwrap();
            let mut seen = HashSet::from([first]);
            let mut last = first;
            for _ in 1..20 {
                last = q.advance(true).unwrap();
                assert!(seen.insert(last), "seed {seed}: {last} played twice");
            }
            let next_round = q.advance(true).unwrap();
            assert_ne!(
                next_round, last,
                "seed {seed}: new round repeats the last song"
            );
        }
    }

    #[test]
    fn shuffle_keeps_the_current_song_and_off_continues_in_list_order() {
        let mut q = Queue::new(7);
        q.start(ids(10), 4);
        q.toggle_shuffle();
        assert_eq!(q.current(), Some(4));
        let rest: HashSet<Id> = q.upcoming().iter().map(|&(_, id)| id).collect();
        assert_eq!(rest, (5..10).collect());
        q.toggle_shuffle();
        assert_eq!(q.current(), Some(4));
        assert_eq!(q.advance(true), Some(5));
    }

    #[test]
    fn back_goes_through_what_actually_played() {
        let mut q = Queue::new(3);
        q.random(ids(10));
        let a = q.current().unwrap();
        let b = q.advance(false).unwrap();
        let c = q.advance(false).unwrap();
        assert_eq!(q.back(10.0), Back::Restart);
        assert_eq!(q.back(1.0), Back::Play(b));
        assert_eq!(q.back(1.0), Back::Play(a));
        assert_eq!(q.back(1.0), Back::Restart);
        assert_eq!(q.advance(false), Some(b));
        assert_eq!(q.advance(false), Some(c));
    }

    #[test]
    fn added_songs_play_next_in_the_order_they_were_added() {
        let mut q = Queue::new(3);
        q.shuffle = true;
        q.start(ids(10), 0);
        q.add_next(7);
        q.add_next(3);
        assert_eq!(q.upcoming()[0].1, 7);
        assert_eq!(q.advance(true), Some(7));
        assert_eq!(q.advance(true), Some(3));
    }

    #[test]
    fn an_added_song_plays_next_also_after_going_back() {
        let mut q = Queue::new(3);
        q.start(ids(10), 0);
        assert_eq!(q.advance(false), Some(1));
        assert_eq!(q.back(1.0), Back::Play(0));
        q.add_next(7);
        assert_eq!(q.then(), Some(7));
        assert_eq!(q.upcoming()[0].1, 7);
        assert_eq!(q.advance(true), Some(7));
        assert_eq!(q.advance(true), Some(1), "then the song left with p");
    }

    #[test]
    fn going_back_does_not_list_a_song_twice() {
        let mut q = Queue::new(3);
        q.start(ids(10), 0);
        q.advance(false);
        q.advance(false);
        q.back(1.0);
        q.back(1.0);
        let next: Vec<Id> = q.upcoming().iter().map(|&(_, id)| id).collect();
        assert_eq!(next, ids(10)[1..].to_vec());
    }

    #[test]
    fn removing_the_playing_song_moves_to_the_one_after_it() {
        let mut q = Queue::new(1);
        q.start(ids(5), 1);
        assert!(q.forget(1));
        assert_eq!(q.current(), None);
        assert_eq!(q.advance(false), Some(2));
        q.remove(q.upcoming()[0].0);
        assert_eq!(q.advance(true), Some(4));
    }

    #[test]
    fn jump_plays_an_upcoming_song() {
        let mut q = Queue::new(1);
        q.start(ids(6), 0);
        let (src, id) = q.upcoming()[3];
        assert_eq!(q.jump(src), Some(id));
        assert_eq!(q.advance(true), Some(id + 1));
    }

    /// Random sequences of everything a person can do. At every step the
    /// current song is known, and within a round of order no song repeats.
    #[test]
    fn random_operations_keep_the_queue_consistent() {
        for seed in 0..300u64 {
            let mut rng = Rng::new(seed ^ 0xABCD);
            let mut q = Queue::new(seed);
            let mut n = 2 + rng.below(12) as u32;
            q.start(ids(n), rng.below(n as usize));
            for step in 0..200 {
                match rng.below(9) {
                    0 | 1 => {
                        q.advance(rng.below(2) == 0);
                    }
                    2 => {
                        q.back(rng.below(6) as f64);
                    }
                    3 => q.toggle_shuffle(),
                    4 => q.add_next(rng.below(n as usize) as Id),
                    5 => {
                        let up = q.upcoming();
                        if !up.is_empty() {
                            q.remove(up[rng.below(up.len())].0);
                        }
                    }
                    6 => {
                        let victim = rng.below(n as usize) as Id;
                        if q.forget(victim) {
                            q.advance(false);
                        }
                    }
                    7 => {
                        n = 2 + rng.below(12) as u32;
                        q.start(ids(n), rng.below(n as usize));
                    }
                    _ => {
                        let up = q.upcoming();
                        if !up.is_empty() {
                            q.jump(up[rng.below(up.len())].0);
                        }
                    }
                }
                let ctx = format!("seed {seed} step {step}: {q:?}");
                let mut seen = HashSet::new();
                assert!(q.order.iter().all(|id| seen.insert(*id)), "{ctx}");
                assert!(q.pos <= q.order.len(), "{ctx}");
                if let Some(e) = q.current {
                    if let Some(at) = e.at {
                        assert_eq!(q.order.get(at), Some(&e.id), "{ctx}");
                    }
                } else {
                    assert!(
                        q.finished || q.order.is_empty() || q.base.is_empty(),
                        "{ctx}"
                    );
                }
                let played_this_round = &q.order[..q.next_index().min(q.order.len())];
                let upcoming: HashSet<Id> = q
                    .upcoming()
                    .iter()
                    .filter(|(s, _)| matches!(s, Source::Order(_)))
                    .map(|&(_, id)| id)
                    .collect();
                assert!(
                    played_this_round.iter().all(|id| !upcoming.contains(id)),
                    "{ctx}"
                );
            }
        }
    }
}
