//! Place where a photo was taken, as written by the camera.

/// A valid place on Earth, in decimal degrees.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Position {
    latitude: f64,
    longitude: f64,
}

/// An angle as EXIF stores it: three numbers and the side they count from.
#[derive(Debug, Clone, Copy)]
pub struct ExifAngle<'a> {
    pub degrees_minutes_seconds: [f64; 3],
    /// `N` or `S` for a latitude, `E` or `W` for a longitude.
    pub side: &'a str,
}

impl Position {
    /// Returns `None` for an impossible place, and for (0, 0), in the Atlantic
    /// Ocean: devices that have no signal yet write it.
    pub fn new(latitude: f64, longitude: f64) -> Option<Self> {
        // Not a number, which 0/0 gives, is in no range.
        let valid = (-90.0..=90.0).contains(&latitude)
            && (-180.0..=180.0).contains(&longitude)
            && (latitude != 0.0 || longitude != 0.0);
        valid.then_some(Self {
            latitude,
            longitude,
        })
    }

    /// Without a side the photo could be in either hemisphere: better no place
    /// than a wrong one.
    pub fn from_exif(latitude: ExifAngle, longitude: ExifAngle) -> Option<Self> {
        Self::new(latitude.degrees('N', 'S')?, longitude.degrees('E', 'W')?)
    }

    pub fn latitude(self) -> f64 {
        self.latitude
    }

    pub fn longitude(self) -> f64 {
        self.longitude
    }
}

impl ExifAngle<'_> {
    fn degrees(self, positive: char, negative: char) -> Option<f64> {
        let [degrees, minutes, seconds] = self.degrees_minutes_seconds;
        let angle = degrees + minutes / 60.0 + seconds / 3600.0;
        match self.side.trim_start().chars().next()?.to_ascii_uppercase() {
            side if side == positive => Some(angle),
            side if side == negative => Some(-angle),
            _ => None,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn angle(degrees_minutes_seconds: [f64; 3], side: &str) -> ExifAngle<'_> {
        ExifAngle {
            degrees_minutes_seconds,
            side,
        }
    }

    #[test]
    fn converts_each_hemisphere() {
        let (height, width) = ([10.0, 30.0, 36.0], [20.0, 15.0, 0.0]);
        for (north, east, latitude, longitude) in [
            ("N", "E", 10.51, 20.25),
            ("S", "W", -10.51, -20.25),
            ("s\0", "e", -10.51, 20.25),
        ] {
            let position = Position::from_exif(angle(height, north), angle(width, east)).unwrap();
            assert!((position.latitude() - latitude).abs() < 1e-9);
            assert!((position.longitude() - longitude).abs() < 1e-9);
        }
    }

    #[test]
    fn refuses_unknown_hemispheres() {
        let valid = [10.0, 0.0, 0.0];
        for (north, east) in [("", "E"), ("N", ""), ("E", "N"), ("?", "E")] {
            let position = Position::from_exif(angle(valid, north), angle(valid, east));
            assert_eq!(position, None, "{north:?} {east:?}");
        }
    }

    #[test]
    fn refuses_impossible_places() {
        for (latitude, longitude) in [
            (0.0, 0.0),
            (-0.0, 0.0),
            (90.1, 0.0),
            (0.0, -180.1),
            (f64::NAN, 1.0),
            (1.0, f64::INFINITY),
        ] {
            assert_eq!(Position::new(latitude, longitude), None);
        }
        // The equator and the Greenwich meridian are real places.
        assert!(Position::new(0.0, 10.0).is_some());
        assert!(Position::new(51.0, 0.0).is_some());
        assert!(Position::new(-90.0, 180.0).is_some());
    }
}
