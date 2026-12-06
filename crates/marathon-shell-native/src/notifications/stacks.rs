//! The lock screen's cards: the unread notifications stacked by app, the
//! app with the newest first, each stack newest on top. A closed stack shows
//! its top; the open one shows every card.

use std::cmp::Reverse;
use std::collections::HashSet;

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Card {
    pub id: i64,
    pub app_id: String,
    pub icon: String,
    pub title: String,
    pub body: String,
    pub timestamp_ms: i64,
}

impl Card {
    /// Within one second, the one posted later is newer.
    fn key(&self) -> Reverse<(i64, i64)> {
        Reverse((self.timestamp_ms, self.id))
    }
}

/// A card as shown: where it sits in its stack, and how big that is.
#[derive(Clone, Debug, PartialEq)]
pub struct Shown {
    pub card: Card,
    pub index: usize,
    pub size: usize,
}

#[derive(Debug, PartialEq)]
pub enum Op {
    Remove(usize),
    Insert(usize),
    Move(usize, usize),
    Change(usize),
}

/// The stack of a notification with no app.
pub fn app(id: &str) -> &str {
    if id.is_empty() {
        "other"
    } else {
        id
    }
}

#[derive(Default)]
pub struct Stacks(Vec<Vec<Card>>);

impl Stacks {
    fn take(&mut self, app: &str) -> Vec<Card> {
        self.0
            .iter()
            .position(|s| s[0].app_id == app)
            .map_or_default(|at| self.0.remove(at))
    }

    fn put(&mut self, stack: Vec<Card>) {
        if let Some(top) = stack.first() {
            let at = self.0.partition_point(|s| s[0].key() < top.key());
            self.0.insert(at, stack);
        }
    }

    pub fn insert(&mut self, card: Card) {
        let mut stack = self.take(&card.app_id);
        let at = stack.partition_point(|c| c.key() < card.key());
        stack.insert(at, card);
        self.put(stack);
    }

    pub fn remove(&mut self, app: &str, id: i64) {
        let mut stack = self.take(app);
        stack.retain(|c| c.id != id);
        self.put(stack);
    }

    pub fn clear(&mut self) {
        self.0.clear();
    }

    pub fn has(&self, app: &str) -> bool {
        self.0.iter().any(|s| s[0].app_id == app)
    }

    pub fn ids(&self, app: &str) -> Vec<i64> {
        self.0
            .iter()
            .filter(|s| s[0].app_id == app)
            .flatten()
            .map(|c| c.id)
            .collect()
    }

    pub fn shown(&self, open: &str) -> Vec<Shown> {
        self.0
            .iter()
            .flat_map(|s| {
                let size = s.len();
                let n = if s[0].app_id == open { size } else { 1 };
                s[..n].iter().enumerate().map(move |(index, c)| Shown {
                    card: c.clone(),
                    index,
                    size,
                })
            })
            .collect()
    }
}

/// The removals (back to front), then a move, insertion or change for each
/// row of `new` that differs (front to back): a card already shown stays.
pub fn ops(old: &[Shown], new: &[Shown]) -> Vec<Op> {
    let wanted: HashSet<i64> = new.iter().map(|s| s.card.id).collect();
    let mut rows: Vec<&Shown> = old.iter().collect();
    let mut out = Vec::new();
    for i in (0..rows.len()).rev() {
        if !wanted.contains(&rows[i].card.id) {
            rows.remove(i);
            out.push(Op::Remove(i));
        }
    }
    for (i, row) in new.iter().enumerate() {
        match rows[i..].iter().position(|r| r.card.id == row.card.id) {
            None => {
                rows.insert(i, row);
                out.push(Op::Insert(i));
            }
            Some(d) => {
                if d > 0 {
                    let moved = rows.remove(i + d);
                    rows.insert(i, moved);
                    out.push(Op::Move(i + d, i));
                }
                if rows[i] != row {
                    out.push(Op::Change(i));
                }
            }
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::{ops, Card, Op, Shown, Stacks};

    fn card(id: i64, app: &str, minutes_ago: i64) -> Card {
        Card {
            id,
            app_id: app.into(),
            title: format!("{app} {id}"),
            timestamp_ms: -minutes_ago * 60_000,
            ..Card::default()
        }
    }

    fn ids(shown: &[Shown]) -> Vec<(i64, usize, usize)> {
        shown.iter().map(|s| (s.card.id, s.index, s.size)).collect()
    }

    fn stacks(cards: &[Card]) -> Stacks {
        let mut stacks = Stacks::default();
        for c in cards {
            stacks.insert(c.clone());
        }
        stacks
    }

    #[test]
    fn stacked_by_app_the_newest_first() {
        let s = stacks(&[
            card(1, "mail", 30),
            card(2, "messages", 20),
            card(3, "mail", 10),
        ]);
        assert_eq!(ids(&s.shown("")), [(3, 0, 2), (2, 0, 1)]);
        assert_eq!(ids(&s.shown("mail")), [(3, 0, 2), (1, 1, 2), (2, 0, 1)]);
        assert_eq!(s.ids("mail"), [3, 1]);
        assert!(s.has("messages") && !s.has("calendar"));
    }

    #[test]
    fn within_one_second_the_later_one_is_on_top() {
        let s = stacks(&[card(1, "mail", 0), card(2, "mail", 0)]);
        assert_eq!(ids(&s.shown("mail")), [(2, 0, 2), (1, 1, 2)]);
    }

    #[test]
    fn a_stack_moves_with_its_top() {
        let mut s = stacks(&[
            card(1, "mail", 30),
            card(2, "messages", 20),
            card(3, "mail", 10),
        ]);
        s.remove("mail", 3);
        assert_eq!(ids(&s.shown("")), [(2, 0, 1), (1, 0, 1)]);
        s.remove("messages", 2);
        assert_eq!(ids(&s.shown("")), [(1, 0, 1)]);
        assert!(!s.has("messages"));
        s.insert(card(4, "messages", 0));
        assert_eq!(ids(&s.shown("")), [(4, 0, 1), (1, 0, 1)]);
        s.remove("mail", 9);
        assert_eq!(ids(&s.shown("")), [(4, 0, 1), (1, 0, 1)]);
    }

    #[test]
    fn only_what_differs_changes() {
        let apply = |old: &[Shown], new: &[Shown]| {
            let mut rows = old.to_vec();
            let ops = ops(old, new);
            for op in &ops {
                match *op {
                    Op::Remove(i) => drop(rows.remove(i)),
                    Op::Insert(i) => rows.insert(i, new[i].clone()),
                    Op::Move(from, to) => {
                        let row = rows.remove(from);
                        rows.insert(to, row);
                    }
                    Op::Change(i) => rows[i].clone_from(&new[i]),
                }
            }
            assert_eq!(rows, new);
            ops
        };
        let mut s = stacks(&[
            card(1, "mail", 30),
            card(2, "messages", 20),
            card(3, "mail", 10),
        ]);
        let closed = s.shown("");
        let open = s.shown("mail");
        assert_eq!(apply(&closed, &open), [Op::Insert(1)]);
        assert_eq!(apply(&open, &closed), [Op::Remove(1)]);
        s.insert(card(4, "calendar", 0));
        assert_eq!(apply(&closed, &s.shown("")), [Op::Insert(0)]);
        let before = s.shown("");
        s.insert(card(5, "messages", 0));
        assert_eq!(apply(&before, &s.shown("")), [Op::Remove(2), Op::Insert(0)]);
        let before = s.shown("");
        s.insert(card(6, "mail", 0));
        assert_eq!(apply(&before, &s.shown("")), [Op::Remove(2), Op::Insert(0)]);
        let before = s.shown("");
        s.remove("calendar", 4);
        let after = s.shown("");
        assert_eq!(apply(&before, &after), [Op::Remove(2)]);
        let mut moved = after.clone();
        moved.swap(0, 1);
        assert_eq!(apply(&after, &moved), [Op::Move(1, 0)]);
        s.remove("mail", 6);
        s.insert(Card {
            title: "edited".into(),
            ..card(6, "mail", 0)
        });
        assert_eq!(apply(&after, &s.shown("")), [Op::Change(0)]);
    }
}
