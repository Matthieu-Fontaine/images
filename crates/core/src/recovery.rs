//! What became of a move that was interrupted, judging by the disk alone.

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Conclusion {
    NotMoved,
    Moved,
    /// The photo is at neither place: someone else touched it since.
    Uncertain,
}

/// Decides from where the photo is now. Another file at the same place, with a
/// different size or date, does not count as the photo.
pub fn conclude(at_source: bool, at_destination: bool) -> Conclusion {
    match (at_source, at_destination) {
        // Even if the destination has a similar file: moving the photo would
        // have left nothing at the source.
        (true, _) => Conclusion::NotMoved,
        (false, true) => Conclusion::Moved,
        (false, false) => Conclusion::Uncertain,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_place_of_the_photo_decides() {
        assert_eq!(conclude(true, false), Conclusion::NotMoved);
        assert_eq!(conclude(true, true), Conclusion::NotMoved);
        assert_eq!(conclude(false, true), Conclusion::Moved);
        assert_eq!(conclude(false, false), Conclusion::Uncertain);
    }
}
