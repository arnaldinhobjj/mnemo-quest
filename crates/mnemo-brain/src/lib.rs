//! The Brain: concept graph and mastery tracking. (Stub for Milestone 0.)

use serde::{Deserialize, Serialize};

/// Mastery state of a concept (see PLAN.md §7.1).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum Mastery {
    Unseen,
    Introduced,
    Learning,
    Known,
    Fading,
    Forgotten,
}

impl Mastery {
    /// Being taught something only reaches `Introduced`; `Known` needs passed recall checks.
    pub fn after_exposure(self) -> Mastery {
        match self {
            Mastery::Unseen | Mastery::Forgotten => Mastery::Introduced,
            other => other,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn exposure_alone_never_means_known() {
        assert_eq!(Mastery::Unseen.after_exposure(), Mastery::Introduced);
        assert_eq!(Mastery::Forgotten.after_exposure(), Mastery::Introduced);
        assert_eq!(Mastery::Known.after_exposure(), Mastery::Known);
    }
}
