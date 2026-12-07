//! What the trainer remembers: an example is new, open (he moved on from a wrong result),
//! skipped (he moved on before a check) or done (he moved on from a right one). No days and no returns: the next example is the next new
//! one, then the next open one, like Rustlings.

use crate::catalog::Example;
use chrono::NaiveDate;
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;

/// How the last visit ended. Old state files wrote `gewusst` / `nochmal`; both still load.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Mark {
    #[serde(alias = "gewusst")]
    Done,
    #[serde(alias = "nochmal")]
    Open,
    /// He went on before anything was checked: no run, no answer.
    Skipped,
}

/// What the trainer remembers about one example folder. Old files also carry `round` and `due`;
/// serde ignores them.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Card {
    /// First day he moved on from it.
    pub seen: Option<NaiveDate>,
    pub last: Option<Mark>,
}

impl Card {
    pub fn is_new(&self) -> bool {
        self.seen.is_none()
    }

    /// Moved on from it with a result that did not match, or before a check: it comes back.
    pub fn is_open(&self) -> bool {
        !self.is_new() && matches!(self.last, Some(Mark::Open | Mark::Skipped))
    }
}

/// The card after he moved on with `mark`.
/// Passing by (skipped) never takes back a check he made on an earlier visit.
pub fn record(card: &Card, mark: Mark, today: NaiveDate) -> Card {
    let last = match (mark, card.last) {
        (Mark::Skipped, Some(earlier @ (Mark::Done | Mark::Open))) => earlier,
        _ => mark,
    };
    Card { seen: card.seen.or(Some(today)), last: Some(last) }
}

/// "neu", "offen", "übersprungen" or "erledigt": the same words in the header and in the list.
pub fn state_word(card: Option<&Card>) -> &'static str {
    match card {
        None => "neu",
        Some(c) if c.is_new() => "neu",
        Some(c) if c.last == Some(Mark::Skipped) => "übersprungen",
        Some(c) if c.is_open() => "offen",
        Some(_) => "erledigt",
    }
}

pub type Cards = BTreeMap<String, Card>;

/// The next example to show: the first new one after `from` in course order (wrapping), else
/// the first open one after `from` (wrapping). `None` when everything is done.
pub fn next(examples: &[Example], cards: &Cards, from: Option<usize>) -> Option<usize> {
    let n = examples.len();
    let start = from.map_or(0, |f| f + 1);
    let card = |i: usize| cards.get(&examples[i].name);
    let order = || (0..n).map(move |k| (start + k) % n);
    order()
        .find(|&i| card(i).is_none_or(Card::is_new))
        .or_else(|| order().find(|&i| card(i).is_some_and(Card::is_open)))
}

/// Per chapter: `(chapter, erledigt, total)`, in course order. Erledigt means the last mark is
/// done, so the number agrees with the word `erledigt` in the header and in the list.
pub fn progress(examples: &[Example], cards: &Cards) -> Vec<(u32, usize, usize)> {
    let mut out: Vec<(u32, usize, usize)> = Vec::new();
    for e in examples {
        let seen = (state_word(cards.get(&e.name)) == "erledigt") as usize;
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

    fn rec(mark: Mark) -> Card {
        record(&Card::default(), mark, day(1))
    }

    #[test]
    fn recording_keeps_the_first_day_and_the_last_mark() {
        let c = record(&rec(Mark::Open), Mark::Done, day(9));
        assert_eq!((c.seen, c.last), (Some(day(1)), Some(Mark::Done)));
        assert!(!c.is_open() && !c.is_new());
        assert!(rec(Mark::Open).is_open());
    }

    #[test]
    fn state_words() {
        assert_eq!(state_word(None), "neu");
        assert_eq!(state_word(Some(&Card::default())), "neu");
        assert_eq!(state_word(Some(&rec(Mark::Open))), "offen");
        assert_eq!(state_word(Some(&rec(Mark::Done))), "erledigt");
    }

    #[test]
    fn new_ones_come_first_then_open_ones_then_nothing() {
        let e = ex(&["04.01a", "04.01b", "04.01c", "05.01a"]);
        let mut cards = Cards::new();
        assert_eq!(next(&e, &cards, None), Some(0));
        cards.insert("04.01a".into(), rec(Mark::Open));
        cards.insert("04.01b".into(), rec(Mark::Done));
        assert_eq!(next(&e, &cards, Some(1)), Some(2), "next new after the current one");
        assert_eq!(next(&e, &cards, Some(3)), Some(2), "wraps to an earlier new one");
        cards.insert("04.01c".into(), rec(Mark::Done));
        cards.insert("05.01a".into(), rec(Mark::Open));
        assert_eq!(next(&e, &cards, Some(1)), Some(3), "no new left: the next open one after the current");
        assert_eq!(next(&e, &cards, Some(3)), Some(0), "open ones wrap");
        cards.insert("04.01a".into(), rec(Mark::Done));
        cards.insert("05.01a".into(), rec(Mark::Done));
        assert_eq!(next(&e, &cards, Some(0)), None);
    }

    #[test]
    fn an_empty_course_has_no_next() {
        assert_eq!(next(&[], &Cards::new(), None), None);
    }

    #[test]
    fn old_state_with_rounds_and_due_dates_still_loads() {
        let old = r#"{"a":{"seen":"2026-12-01","last":"nochmal","round":1,"due":"2026-12-11"},
                      "b":{"seen":"2026-12-02","last":"gewusst","round":0,"due":null}}"#;
        let cards: Cards = serde_json::from_str(old).unwrap();
        assert_eq!(state_word(cards.get("a")), "offen");
        assert_eq!(state_word(cards.get("b")), "erledigt");
        assert!(serde_json::to_string(&cards).unwrap().contains(r#""last":"open""#));
    }

    #[test]
    fn progress_per_chapter() {
        let e = ex(&["04.01a", "04.01b", "05.01a"]);
        let mut cards = Cards::new();
        cards.insert("04.01b".into(), rec(Mark::Open));
        assert_eq!(progress(&e, &cards), [(4, 0, 2), (5, 0, 1)], "seen and open is not done");
        cards.insert("04.01a".into(), rec(Mark::Done));
        assert_eq!(progress(&e, &cards), [(4, 1, 2), (5, 0, 1)]);
    }

    #[test]
    fn a_skip_says_uebersprungen_comes_back_and_never_takes_back_a_check() {
        let skipped = rec(Mark::Skipped);
        assert_eq!(state_word(Some(&skipped)), "übersprungen");
        assert!(skipped.is_open(), "it comes back like an open one");
        assert_eq!(record(&rec(Mark::Done), Mark::Skipped, day(3)).last, Some(Mark::Done));
        assert_eq!(record(&rec(Mark::Open), Mark::Skipped, day(3)).last, Some(Mark::Open));
        assert_eq!(record(&skipped, Mark::Done, day(3)).last, Some(Mark::Done));
        let e = ex(&["04.01a", "04.01b"]);
        let mut cards = Cards::new();
        cards.insert("04.01a".into(), rec(Mark::Done));
        cards.insert("04.01b".into(), skipped);
        assert_eq!(next(&e, &cards, Some(1)), Some(1));
        assert!(serde_json::to_string(&cards).unwrap().contains(r#""last":"skipped""#));
    }

    /// Guard for the class: the header number is exactly the examples the list calls erledigt.
    #[test]
    fn progress_counts_what_the_list_calls_erledigt() {
        let e = ex(&["04.01a", "04.01b", "04.01c", "05.01a"]);
        let mut cards = Cards::new();
        cards.insert("04.01a".into(), rec(Mark::Done));
        cards.insert("04.01b".into(), rec(Mark::Open));
        cards.insert("05.01a".into(), record(&rec(Mark::Open), Mark::Done, day(2)));
        let done = progress(&e, &cards).iter().map(|c| c.1).sum::<usize>();
        let words = e.iter().filter(|x| state_word(cards.get(&x.name)) == "erledigt").count();
        assert_eq!(done, words);
    }
}
