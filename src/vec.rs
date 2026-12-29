pub fn pair_elements<T: Clone>(vec: Vec<T>) -> Vec<(T, T)> {
    let mut pairs = Vec::new();

    let mut iter = vec.into_iter();

    while let (Some(first), Some(second)) = (iter.next(), iter.next()) {
        pairs.push((first, second));
    }

    pairs
}

/// Appends `value` only when it is not already present.
/// Returns `true` when the value was added.
pub fn push_unique<T: PartialEq>(vec: &mut Vec<T>, value: T) -> bool {
    if vec.contains(&value) {
        false
    } else {
        vec.push(value);
        true
    }
}

/// Removes duplicates from a vector while preserving first-occurrence order.
pub fn deduplicate_preserving_order<T: Eq + std::hash::Hash + Clone>(vec: &mut Vec<T>) {
    let mut seen = std::collections::HashSet::new();
    vec.retain(|value| seen.insert(value.clone()));
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn pushes_unique_values() {
        let mut values = vec![1, 2];
        assert!(!push_unique(&mut values, 2));
        assert!(push_unique(&mut values, 3));
        assert_eq!(values, vec![1, 2, 3]);
    }

    #[test]
    fn preserves_first_occurrence_order() {
        let mut values = vec!["b", "a", "b", "c", "a"];
        deduplicate_preserving_order(&mut values);
        assert_eq!(values, vec!["b", "a", "c"]);
    }
}
