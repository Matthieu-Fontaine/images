//! Rules of an import: which files must be read to know whether they are new.

use std::collections::{HashMap, HashSet};

/// Tells, for each size of the files to import, whether that file must be
/// compared by its content.
///
/// Two files of different sizes cannot be identical. So a file whose size is
/// found neither in the library nor elsewhere in the sources is new for certain,
/// and does not have to be read before the copy.
pub fn must_compare(sizes: &[u64], library: &HashSet<u64>) -> Vec<bool> {
    let mut occurrences: HashMap<u64, usize> = HashMap::new();
    for size in sizes {
        *occurrences.entry(*size).or_default() += 1;
    }
    sizes
        .iter()
        .map(|size| library.contains(size) || occurrences[size] > 1)
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_a_size_met_nowhere_else_proves_that_a_file_is_new() {
        let library = HashSet::from([10, 20]);
        assert_eq!(
            must_compare(&[10, 30, 40, 40, 50], &library),
            [true, false, true, true, false]
        );
        assert!(must_compare(&[], &library).is_empty());
    }
}
