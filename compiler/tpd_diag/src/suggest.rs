//! "Did you mean" matching shared by every stage.
//!
//! The checker, the language front end and the fixer all need the same answer to "which known
//! name is close enough to this one". Keeping one implementation means the threshold and the
//! tie-breaking (first candidate in iteration order) never drift apart.

use tpd_span::Name;

/// Largest edit distance a suggestion may have.
pub const MAX_DISTANCE: usize = 2;

/// Levenshtein edit distance with an early size cutoff.
///
/// Returns a value above [`MAX_DISTANCE`] as soon as the length difference makes a short
/// distance impossible, so callers can filter without paying for the matrix.
#[must_use]
pub fn levenshtein(left: &str, right: &str) -> usize {
    let left: Vec<char> = left.chars().collect();
    let right: Vec<char> = right.chars().collect();
    if left.is_empty() {
        return right.len();
    }
    if right.is_empty() {
        return left.len();
    }
    if left.len().abs_diff(right.len()) > MAX_DISTANCE.saturating_add(1) {
        return usize::MAX / 2;
    }
    let mut previous: Vec<usize> = (0..=right.len()).collect();
    let mut current = vec![0_usize; right.len().saturating_add(1)];
    for (index, left_char) in left.iter().enumerate() {
        current[0] = index.saturating_add(1);
        for (right_index, right_char) in right.iter().enumerate() {
            let cost = usize::from(left_char != right_char);
            current[right_index + 1] = (previous[right_index] + cost)
                .min(previous[right_index + 1] + 1)
                .min(current[right_index] + 1);
        }
        std::mem::swap(&mut previous, &mut current);
    }
    previous.get(right.len()).copied().unwrap_or(usize::MAX / 2)
}

/// Closest candidate within [`MAX_DISTANCE`].
///
/// Ties keep the earliest candidate, which makes suggestions depend on the caller's iteration
/// order rather than on hash order.
#[must_use]
pub fn nearest<'a>(candidates: impl IntoIterator<Item = &'a str>, target: &str) -> Option<&'a str> {
    let mut best: Option<(usize, &'a str)> = None;
    for candidate in candidates {
        let distance = levenshtein(target, candidate);
        if distance > MAX_DISTANCE {
            continue;
        }
        if best.is_none_or(|(best_distance, _)| distance < best_distance) {
            best = Some((distance, candidate));
        }
    }
    best.map(|(_, candidate)| candidate)
}

/// Closest candidate as a shared [`Name`].
#[must_use]
pub fn nearest_name<'a>(
    candidates: impl IntoIterator<Item = &'a str>,
    target: &str,
) -> Option<Name> {
    nearest(candidates, target).map(Name::new)
}
