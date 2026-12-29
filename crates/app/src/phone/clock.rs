//! Turns the dates of a phone into instants.

use mtp_rs::DateTime;
use rusqlite::{Connection, OptionalExtension};

/// Phones write the time their clock shows, without saying in which time zone.
/// It is taken for that of the computer, which is right unless one of them has
/// travelled.
///
/// The standard library knows nothing of time zones, and the difference with
/// universal time changes in summer. SQLite asks the system, as the index
/// already does: this connection has no file and no table.
pub struct LocalClock(Connection);

impl LocalClock {
    pub fn new() -> rusqlite::Result<Self> {
        Connection::open_in_memory().map(Self)
    }

    /// `None` if this date does not exist.
    pub fn seconds_since_1970(&self, date: DateTime) -> rusqlite::Result<Option<i64>> {
        if date.offset.is_some() {
            return Ok(date.to_unix_seconds());
        }
        let text = format!(
            "{:04}-{:02}-{:02} {:02}:{:02}:{:02}",
            date.year, date.month, date.day, date.hour, date.minute, date.second
        );
        self.0
            .prepare_cached("SELECT CAST(strftime('%s', ?1, 'utc') AS INTEGER)")?
            .query_row([text], |row| row.get(0))
            .optional()
            .map(Option::flatten)
    }
}

#[cfg(test)]
mod tests {
    use mtp_rs::UtcOffset;

    use super::*;

    /// Whatever the time zone of the machine that runs the test.
    #[test]
    fn a_date_without_time_zone_is_that_of_the_computer() {
        let clock = LocalClock::new().unwrap();
        // One in winter, one in summer.
        for (month, expected) in [(1, "2024-01-18 10:00:37"), (7, "2024-07-18 10:00:37")] {
            let date = DateTime::new(2024, month, 18, 10, 0, 37).unwrap();
            let seconds = clock.seconds_since_1970(date).unwrap().unwrap();
            let shown: String = clock
                .0
                .query_row(
                    "SELECT datetime(?1, 'unixepoch', 'localtime')",
                    [seconds],
                    |row| row.get(0),
                )
                .unwrap();
            assert_eq!(shown, expected);
        }
    }

    #[test]
    fn a_date_with_a_time_zone_is_exact() {
        let clock = LocalClock::new().unwrap();
        let date =
            DateTime::from_unix_seconds(1_700_000_000, UtcOffset::from_minutes(330).unwrap());
        let seconds = clock.seconds_since_1970(date.unwrap()).unwrap();
        assert_eq!(seconds, Some(1_700_000_000));
    }
}
