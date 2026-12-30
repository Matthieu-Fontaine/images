//! The history shown to the user: moves and imports of the open library, and what
//! was said of the faces, which is common to every library.

use std::collections::VecDeque;

use serde::Serialize;

use crate::arrange::{Operation, PastImport};
use crate::faces::Correction;

/// Number of events sent at once.
pub const PAGE: u32 = 20;

/// One line of the history.
#[derive(Debug, PartialEq, Eq, Serialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum Event {
    Move(Operation),
    Import(PastImport),
    Correction(Correction),
}

impl Event {
    /// `None` for a correction made before the dates were kept.
    fn date(&self) -> Option<&str> {
        match self {
            Self::Move(operation) => Some(&operation.started_at),
            Self::Import(import) => Some(&import.started_at),
            Self::Correction(correction) => correction.made_at.as_deref(),
        }
    }
}

/// One page of the three lists together, latest first. Those without a date come
/// last.
///
/// Each list must be in this order already, and keeps its own, even if the clock
/// of the computer has been set back meanwhile: a page never skips nor repeats a
/// line.
pub fn page(
    operations: Vec<Operation>,
    imports: Vec<PastImport>,
    corrections: Vec<Correction>,
) -> Vec<Event> {
    let mut lists: [VecDeque<Event>; 3] = [
        operations.into_iter().map(Event::Move).collect(),
        imports.into_iter().map(Event::Import).collect(),
        corrections.into_iter().map(Event::Correction).collect(),
    ];
    let events = std::iter::from_fn(|| {
        lists
            .iter_mut()
            .max_by(|one, other| next_date(one).cmp(&next_date(other)))?
            .pop_front()
    });
    events.take(PAGE as usize).collect()
}

/// An empty list gives `None`, which is less than `Some(None)`, an event without a
/// date, itself less than any date.
fn next_date(list: &VecDeque<Event>) -> Option<Option<&str>> {
    list.front().map(Event::date)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn operation(id: i64, started_at: &str) -> Operation {
        Operation {
            id,
            started_at: started_at.to_owned(),
            undoes: None,
            source: None,
            destination: None,
            moved: 1,
            undone: 0,
            refused: 0,
            uncertain: 0,
        }
    }

    fn import(id: i64, started_at: &str) -> PastImport {
        PastImport {
            id,
            started_at: started_at.to_owned(),
            folder: "Import".to_owned(),
            copied: 1,
            refused: 0,
            uncertain: 0,
        }
    }

    fn correction(id: i64, made_at: Option<&str>) -> Correction {
        Correction {
            id,
            action: "name".to_owned(),
            before: None,
            after: Some("Léa".to_owned()),
            faces: 0,
            made_at: made_at.map(str::to_owned),
            undone_at: None,
        }
    }

    fn ids(events: &[Event]) -> Vec<i64> {
        let id = |event: &Event| match event {
            Event::Move(operation) => operation.id,
            Event::Import(import) => import.id,
            Event::Correction(correction) => correction.id,
        };
        events.iter().map(id).collect()
    }

    #[test]
    fn everything_is_shown_together_and_what_has_no_date_comes_last() {
        let events = page(
            vec![operation(1, "2026-12-29"), operation(2, "2026-12-01")],
            vec![import(3, "2026-12-28")],
            vec![
                correction(4, Some("2026-12-30")),
                correction(5, Some("2026-12-15")),
                correction(6, None),
                correction(7, None),
            ],
        );
        assert_eq!(ids(&events), [4, 1, 3, 5, 2, 6, 7]);
    }

    #[test]
    fn a_clock_set_back_does_not_change_the_order_of_a_list() {
        let events = page(
            vec![operation(3, "2026-12-01"), operation(2, "2026-12-29")],
            Vec::new(),
            vec![correction(1, Some("2026-12-15"))],
        );
        assert_eq!(ids(&events), [1, 3, 2]);
    }
}
