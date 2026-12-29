//! Date a video was filmed, as written in the file.

use crate::capture_date::CaptureDate;

/// Unlike photos, most videos give their date in universal time. Turning it into
/// local time needs the time zone of the computer, which is not known here.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum RecordedDate {
    /// Time of the place where the video was filmed.
    Local(CaptureDate),
    Utc(CaptureDate),
}

/// The formats that contain these dates are younger than this. Earlier ones come
/// from a clock that was never set: 1904 and 1970 are where they start counting.
const FIRST_YEAR: &str = "1990";

impl RecordedDate {
    /// Reads `2021-07-14T10:30:00.000000Z` (universal time), or the same without
    /// `Z` or followed by a time zone, such as `+0200` (local time).
    pub fn parse(text: &str) -> Option<Self> {
        let date = CaptureDate::from_iso(text.get(..19)?)?;
        // ISO dates have the same order as their texts.
        if date.as_str() < FIRST_YEAR {
            return None;
        }
        Some(if text.ends_with('Z') {
            Self::Utc(date)
        } else {
            Self::Local(date)
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn tells_local_from_universal_time() {
        let date = |text| CaptureDate::from_iso(text).unwrap();
        assert_eq!(
            RecordedDate::parse("2021-07-14T08:30:00.000000Z"),
            Some(RecordedDate::Utc(date("2021-07-14T08:30:00")))
        );
        for text in ["2021-07-14T10:30:00+0200", "2021-07-14 10:30:00"] {
            assert_eq!(
                RecordedDate::parse(text),
                Some(RecordedDate::Local(date("2021-07-14T10:30:00"))),
                "{text}"
            );
        }
    }

    #[test]
    fn refuses_clocks_that_were_never_set() {
        for text in [
            "1904-01-01T00:00:00.000000Z",
            "1970-01-01T00:00:00.000000Z",
            "2021-02-30T00:00:00Z",
            "2021",
            "été 2021, à la plage",
            "",
        ] {
            assert_eq!(RecordedDate::parse(text), None, "{text}");
        }
    }
}
