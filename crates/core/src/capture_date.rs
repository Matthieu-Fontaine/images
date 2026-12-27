//! Date a photo was taken, as written by the camera.

/// A valid date and time, without time zone: cameras record the local time of
/// the place, which is also what the user expects to see.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CaptureDate(String);

impl CaptureDate {
    /// Reads the EXIF form, `YYYY:MM:DD HH:MM:SS`.
    ///
    /// Returns `None` for impossible dates: a camera whose clock was never set
    /// often writes `0000:00:00 00:00:00` or spaces.
    pub fn from_exif(text: &str) -> Option<Self> {
        let (date, time) = text.trim_end_matches(['\0', ' ']).split_once(' ')?;
        let [year, month, day] = three_numbers(date)?;
        let [hour, minute, second] = three_numbers(time)?;

        // 1826 is the year of the oldest surviving photograph.
        let valid = (1826..=9999).contains(&year)
            && (1..=12).contains(&month)
            && (1..=days_in_month(year, month)).contains(&day)
            && hour < 24
            && minute < 60
            && second < 60;
        valid.then(|| {
            Self(format!(
                "{year:04}-{month:02}-{day:02}T{hour:02}:{minute:02}:{second:02}"
            ))
        })
    }

    /// Reads back the form given by [`as_str`](Self::as_str).
    pub fn from_iso(text: &str) -> Option<Self> {
        Self::from_exif(&text.replace('-', ":").replace('T', " "))
    }

    /// ISO form, `YYYY-MM-DDTHH:MM:SS`: its alphabetical order is chronological.
    pub fn as_str(&self) -> &str {
        &self.0
    }
}

fn three_numbers(text: &str) -> Option<[u32; 3]> {
    let mut parts = text.split(':').map(|part| part.parse().ok());
    let numbers = [parts.next()??, parts.next()??, parts.next()??];
    parts.next().is_none().then_some(numbers)
}

fn days_in_month(year: u32, month: u32) -> u32 {
    let leap_year =
        year.is_multiple_of(4) && (!year.is_multiple_of(100) || year.is_multiple_of(400));
    match month {
        2 if leap_year => 29,
        2 => 28,
        4 | 6 | 9 | 11 => 30,
        _ => 31,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reads_exif_dates() {
        let date = CaptureDate::from_exif("2020:02:29 08:05:09").unwrap();
        assert_eq!(date.as_str(), "2020-02-29T08:05:09");
        assert!(CaptureDate::from_exif("2020:02:29 08:05:09\0").is_some());
        assert_eq!(CaptureDate::from_iso(date.as_str()), Some(date));
    }

    #[test]
    fn rejects_unset_or_impossible_dates() {
        for text in [
            "0000:00:00 00:00:00",
            "    :  :     :  :  ",
            "2021:02:29 08:05:09",
            "2020:13:01 08:05:09",
            "2020:01:01 24:00:00",
            "2020:01:01",
            "",
        ] {
            assert_eq!(CaptureDate::from_exif(text), None, "{text:?}");
        }
    }
}
