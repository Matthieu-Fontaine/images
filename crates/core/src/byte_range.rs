//! Part of a file, as a browser asks for it in the `Range` header.

/// Both ends are included, as in the header.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ByteRange {
    pub first: u64,
    pub last: u64,
}

impl ByteRange {
    /// Reads `bytes=10-19`, `bytes=10-` (to the end) or `bytes=-10` (the last
    /// ten), for a file of `size` bytes.
    ///
    /// Returns `None` if nothing in the file corresponds. Several ranges at once
    /// are not supported: players do not ask for them.
    pub fn parse(header: &str, size: u64) -> Option<Self> {
        let (first, last) = header.strip_prefix("bytes=")?.trim().split_once('-')?;
        let end = size.checked_sub(1)?;
        let (first, last) = if first.is_empty() {
            let length: u64 = last.parse().ok().filter(|length| *length > 0)?;
            (size.saturating_sub(length), end)
        } else if last.is_empty() {
            (first.parse().ok()?, end)
        } else {
            (first.parse().ok()?, last.parse::<u64>().ok()?.min(end))
        };
        (first <= last).then_some(Self { first, last })
    }

    pub fn length(self) -> u64 {
        self.last - self.first + 1
    }

    /// The beginning of this range, if it is longer than `length`, which must
    /// not be zero.
    pub fn at_most(self, length: u64) -> Self {
        let last = self.first.saturating_add(length.saturating_sub(1));
        Self {
            first: self.first,
            last: self.last.min(last),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn parse(header: &str) -> Option<(u64, u64)> {
        ByteRange::parse(header, 100).map(|range| (range.first, range.last))
    }

    #[test]
    fn reads_the_three_forms() {
        assert_eq!(parse("bytes=10-19"), Some((10, 19)));
        assert_eq!(parse("bytes=10-"), Some((10, 99)));
        assert_eq!(parse("bytes=-10"), Some((90, 99)));
        // Beyond the end means until the end.
        assert_eq!(parse("bytes=10-500"), Some((10, 99)));
        assert_eq!(parse("bytes=-500"), Some((0, 99)));
    }

    #[test]
    fn refuses_what_is_not_in_the_file() {
        for header in [
            "bytes=100-",
            "bytes=20-10",
            "bytes=-0",
            "bytes=-",
            "bytes=a-b",
            "bytes=0-1,5-6",
            "bytes=0-99999999999999999999",
            "items=0-1",
            "",
        ] {
            assert_eq!(parse(header), None, "{header:?}");
        }
        assert_eq!(ByteRange::parse("bytes=0-", 0), None);
    }

    #[test]
    fn a_long_range_is_shortened() {
        let range = ByteRange {
            first: 10,
            last: 99,
        };
        assert_eq!(range.length(), 90);
        assert_eq!(
            range.at_most(20),
            ByteRange {
                first: 10,
                last: 29
            }
        );
        assert_eq!(range.at_most(90), range);
    }
}
