//! Lightweight bundled index of the yuhonas/free-exercise-db dataset (id + English name).
//!
//! Only the index is shipped; images are fetched at runtime by [`crate::exercise_image`].

use std::sync::OnceLock;

use serde::{Deserialize, Serialize};

const INDEX_JSON: &str = include_str!("../data/exercise_index.json");

/// First and last frame numbers of the reference demonstration images (0.jpg and 1.jpg).
pub const EXERCISE_REFERENCE_FRAMES: &[u8] = &[0, 1];

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ExerciseReference {
    pub id: String,
    pub name: String,
}

fn index() -> &'static [ExerciseReference] {
    static INDEX: OnceLock<Vec<ExerciseReference>> = OnceLock::new();
    INDEX.get_or_init(|| {
        serde_json::from_str(INDEX_JSON).expect("bundled exercise index must be valid JSON")
    })
}

/// All bundled exercise references in dataset order.
pub fn exercise_index() -> &'static [ExerciseReference] {
    index()
}

pub fn find_exercise_reference(id: &str) -> Option<&'static ExerciseReference> {
    index().iter().find(|item| item.id == id)
}

pub fn is_known_exercise_id(id: &str) -> bool {
    find_exercise_reference(id).is_some()
}

/// Compact `id|name` lines for the Gemini prompt, computed once.
pub fn compact_exercise_index() -> &'static str {
    static COMPACT: OnceLock<String> = OnceLock::new();
    COMPACT.get_or_init(|| {
        index()
            .iter()
            .map(|item| format!("{}|{}", item.id, item.name))
            .collect::<Vec<_>>()
            .join("\n")
    })
}

/// Returns the trimmed id only when it exists in the bundled index.
pub fn sanitize_reference_id(value: Option<&str>) -> Option<String> {
    value
        .map(str::trim)
        .filter(|id| is_known_exercise_id(id))
        .map(str::to_owned)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn bundled_index_is_unique_non_empty_and_contains_known_exercises() {
        let items = exercise_index();
        assert_eq!(items.len(), 897);
        assert!(is_known_exercise_id("3_4_Sit-Up"));
        assert!(is_known_exercise_id("Barbell_Squat"));
        assert!(!is_known_exercise_id(""));
        assert!(!is_known_exercise_id("../Barbell_Squat"));
        assert!(!is_known_exercise_id("barbell_squat"));
        assert!(!is_known_exercise_id("Unknown_Exercise"));
        assert!(!is_known_exercise_id("Barbell_Squat/0"));

        let mut ids: Vec<&str> = items.iter().map(|item| item.id.as_str()).collect();
        ids.sort_unstable();
        let before = ids.len();
        ids.dedup();
        assert_eq!(ids.len(), before, "ids must be unique");
        for item in items {
            assert!(!item.id.is_empty());
            assert!(!item.name.trim().is_empty());
            assert!(
                item.id
                    .chars()
                    .all(|c| c.is_ascii_alphanumeric() || c == '_' || c == '-'),
                "unsafe id {:?}",
                item.id
            );
            assert!(item.id.len() <= 64);
            assert!(item.name.chars().count() <= 100);
        }

        let compact = compact_exercise_index();
        assert!(compact.lines().count() == items.len());
        assert!(compact.contains("3_4_Sit-Up|3/4 Sit-Up"));
    }

    #[test]
    fn sanitize_reference_id_trims_and_rejects_unknown_or_hostile_values() {
        assert_eq!(
            sanitize_reference_id(Some("  Barbell_Squat  ")).as_deref(),
            Some("Barbell_Squat")
        );
        for bad in [
            None,
            Some(""),
            Some("   "),
            Some("../Barbell_Squat"),
            Some("Barbell_Squat/0"),
            Some("Barbell_Squat%2F0"),
            Some("barbell_squat"),
            Some("not_a_real_exercise"),
        ] {
            assert_eq!(sanitize_reference_id(bad), None, "{bad:?}");
        }
    }
}
