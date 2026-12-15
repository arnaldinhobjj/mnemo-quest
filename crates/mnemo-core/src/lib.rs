//! Orchestrator crate: sessions, lesson engine, event bus. (Stub for Milestone 0.)

pub mod activity;
pub mod blank;
pub mod chat;
pub mod chat_store;
pub mod checks;
pub mod diagnosis;
pub mod feedback;
pub mod flash;
pub mod game;
pub mod mastery;
pub mod order;
pub mod palace;
pub mod paper;
pub mod practice;
pub mod project;
pub mod quiz;
pub mod recall;
pub mod reminders;
pub mod rhythm;
pub mod store;
pub mod teaching;
pub mod team;
pub mod video;

use serde::{Deserialize, Serialize};

/// How deep the user wants to go on a concept (see PLAN.md §5.1).
#[derive(
    Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Default, Serialize, Deserialize,
)]
pub enum Depth {
    Glance = 1,
    #[default]
    Overview,
    Working,
    Deep,
    Mastery,
}

impl Depth {
    pub const ALL: [Depth; 5] = [
        Depth::Glance,
        Depth::Overview,
        Depth::Working,
        Depth::Deep,
        Depth::Mastery,
    ];

    pub fn label(self) -> &'static str {
        match self {
            Depth::Glance => "Glance",
            Depth::Overview => "Overview",
            Depth::Working => "Working",
            Depth::Deep => "Deep",
            Depth::Mastery => "Mastery",
        }
    }

    /// What the learner should get out of a lesson at this depth.
    pub fn goal(self) -> &'static str {
        match self {
            Depth::Glance => "what it is, in a minute",
            Depth::Overview => "the core idea and why it matters",
            Depth::Working => "enough to apply it, with worked examples",
            Depth::Deep => "the internals and the edge cases",
            Depth::Mastery => "enough to teach it and link it to other fields",
        }
    }

    /// Rough number of memory-palace loci a lesson at this depth targets.
    pub fn target_loci(self) -> std::ops::RangeInclusive<u32> {
        match self {
            Depth::Glance => 1..=2,
            Depth::Overview => 4..=6,
            Depth::Working => 8..=12,
            Depth::Deep => 12..=30,
            Depth::Mastery => 20..=60,
        }
    }
}

impl std::fmt::Display for Depth {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(self.label())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn depth_is_ordered() {
        assert!(Depth::Glance < Depth::Mastery);
        assert!(Depth::Working.target_loci().start() > Depth::Overview.target_loci().end());
        assert_eq!(Depth::ALL.len(), 5);
        assert_eq!(Depth::default(), Depth::Overview);
        assert_eq!(Depth::Mastery.to_string(), "Mastery");
    }
}
