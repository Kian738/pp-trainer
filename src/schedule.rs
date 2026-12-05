//! When an example comes back. Same rule as the "Nochmal" line in the study planner:
//! `nochmal` brings it back after 3 days; `nochmal` again on that return moves it one round on
//! (10, then 30 days); `gewusst` ends it.

use crate::catalog::Example;
use chrono::NaiveDate;
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;

pub const RETURN_DAYS: [i64; 3] = [3, 10, 30];

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Grade {
    Gewusst,
    Nochmal,
}

/// What the trainer remembers about one example folder.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Card {
    /// First day he graded it.
    pub seen: Option<NaiveDate>,
    pub last: Option<Grade>,
    /// Index into [`RETURN_DAYS`] of the current return.
    pub round: usize,
    /// When it comes back; `None` once it is known.
    pub due: Option<NaiveDate>,
}

impl Card {
    pub fn is_due(&self, today: NaiveDate) -> bool {
        self.due.is_some_and(|d| d <= today)
    }
}

/// The card after he pressed `g`.
pub fn grade(card: &Card, g: Grade, today: NaiveDate) -> Card {
    let seen = card.seen.or(Some(today));
    match g {
        Grade::Gewusst => Card { seen, last: Some(g), round: card.round, due: None },
        Grade::Nochmal => {
            // A return that came up moves one round on; a fresh answer starts at round 0.
            let round = if card.is_due(today) { (card.round + 1).min(RETURN_DAYS.len() - 1) } else { 0 };
            Card { seen, last: Some(g), round, due: Some(today + chrono::Days::new(RETURN_DAYS[round] as u64)) }
        }
    }
}

pub type Cards = BTreeMap<String, Card>;

/// The next example to show: returns that are due (oldest first, then course order),
/// otherwise the first new one after `from` in course order, wrapping around.
/// `None` when everything is graded and nothing is due.
pub fn next(examples: &[Example], cards: &Cards, today: NaiveDate, from: Option<usize>) -> Option<usize> {
    let card = |i: usize| cards.get(&examples[i].name);
    let due = (0..examples.len())
        .filter(|&i| card(i).is_some_and(|c| c.is_due(today)))
        .min_by_key(|&i| (card(i).and_then(|c| c.due), i));
    if due.is_some() {
        return due;
    }
    let n = examples.len();
    let start = from.map_or(0, |f| f + 1);
    (0..n).map(|k| (start + k) % n).find(|&i| card(i).is_none_or(|c| c.seen.is_none()))
}

/// The earliest future return, for the "alles durch" screen.
pub fn next_return<'a>(examples: &'a [Example], cards: &Cards) -> Option<(&'a Example, NaiveDate)> {
    examples.iter().filter_map(|e| Some((e, cards.get(&e.name)?.due?))).min_by_key(|(_, d)| *d)
}

/// Per chapter: `(chapter, graded at least once, total)`, in course order.
pub fn progress(examples: &[Example], cards: &Cards) -> Vec<(u32, usize, usize)> {
    let mut out: Vec<(u32, usize, usize)> = Vec::new();
    for e in examples {
        let seen = cards.get(&e.name).is_some_and(|c| c.seen.is_some()) as usize;
        match out.last_mut() {
            Some(last) if last.0 == e.chapter => {
                last.1 += seen;
                last.2 += 1;
            }
            _ => out.push((e.chapter, seen, 1)),
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    fn day(d: u32) -> NaiveDate {
        NaiveDate::from_ymd_opt(2026, 12, d).unwrap()
    }

    fn ex(names: &[&str]) -> Vec<Example> {
        names
            .iter()
            .map(|n| Example {
                name: n.to_string(),
                chapter: n[..2].parse().unwrap(),
                label: (*n).into(),
                topic: String::new(),
                files: vec!["p.c".into()],
            })
            .collect()
    }

    #[test]
    fn nochmal_comes_back_after_3_10_30() {
        let c = grade(&Card::default(), Grade::Nochmal, day(1));
        assert_eq!((c.round, c.due), (0, Some(day(4))));
        let c = grade(&c, Grade::Nochmal, day(4));
        assert_eq!((c.round, c.due), (1, Some(day(14))));
        let c = grade(&c, Grade::Nochmal, day(14));
        assert_eq!((c.round, c.due), (2, Some(NaiveDate::from_ymd_opt(2027, 1, 13).unwrap())));
        let c = grade(&c, Grade::Nochmal, NaiveDate::from_ymd_opt(2027, 1, 13).unwrap());
        assert_eq!(c.round, 2, "stays at 30 days");
        assert_eq!(c.seen, Some(day(1)), "first day stays");
    }

    #[test]
    fn gewusst_ends_it() {
        let c = grade(&Card::default(), Grade::Nochmal, day(1));
        let c = grade(&c, Grade::Gewusst, day(4));
        assert_eq!((c.due, c.last), (None, Some(Grade::Gewusst)));
        assert!(!c.is_due(day(31)));
    }

    #[test]
    fn nochmal_before_the_return_starts_over() {
        let c = grade(&Card::default(), Grade::Nochmal, day(1));
        let c = grade(&c, Grade::Nochmal, day(4));
        let c = grade(&c, Grade::Nochmal, day(5)); // browsed back to it early
        assert_eq!((c.round, c.due), (0, Some(day(8))));
    }

    #[test]
    fn due_returns_come_before_new_ones() {
        let e = ex(&["04.01a", "04.01b", "04.01c", "05.01a"]);
        let mut cards = Cards::new();
        assert_eq!(next(&e, &cards, day(1), None), Some(0));
        cards.insert("04.01a".into(), grade(&Card::default(), Grade::Gewusst, day(1)));
        cards.insert("04.01b".into(), grade(&Card::default(), Grade::Nochmal, day(1)));
        assert_eq!(next(&e, &cards, day(1), Some(1)), Some(2), "next new after current");
        assert_eq!(next(&e, &cards, day(4), Some(2)), Some(1), "due return first");
    }

    #[test]
    fn new_ones_wrap_and_finish() {
        let e = ex(&["04.01a", "04.01b"]);
        let mut cards = Cards::new();
        cards.insert("04.01b".into(), grade(&Card::default(), Grade::Gewusst, day(1)));
        assert_eq!(next(&e, &cards, day(1), Some(1)), Some(0), "wraps to an earlier new one");
        cards.insert("04.01a".into(), grade(&Card::default(), Grade::Nochmal, day(1)));
        assert_eq!(next(&e, &cards, day(2), Some(0)), None);
        assert_eq!(next_return(&e, &cards).map(|(x, d)| (x.name.as_str(), d)), Some(("04.01a", day(4))));
    }

    #[test]
    fn progress_per_chapter() {
        let e = ex(&["04.01a", "04.01b", "05.01a"]);
        let mut cards = Cards::new();
        cards.insert("04.01b".into(), grade(&Card::default(), Grade::Nochmal, day(1)));
        assert_eq!(progress(&e, &cards), [(4, 1, 2), (5, 0, 1)]);
    }
}
