//! AI providers: Claude (Anthropic's Messages API) and a model on the learner's own
//! computer (any OpenAI-compatible local server). [`Backend`] is either one, so a caller
//! can send the same request to whichever the learner chose.

pub mod anthropic;
pub mod keys;
pub mod local;
pub mod video;

use std::sync::atomic::AtomicBool;

use serde::{Deserialize, Serialize};

/// Roles a model can be assigned to (see PLAN.md §4).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum Role {
    Tutor,
    Planner,
    Examiner,
    Extractor,
    Illustrator,
    PartChat,
}

#[derive(Debug, Clone, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub struct ProviderId(pub String);

/// An AI that can answer a chat request.
#[derive(Debug, Clone)]
pub enum Backend {
    /// Claude; the request's `model` says which one.
    Claude(anthropic::Config),
    /// A model on a local server; the request's `model` is ignored.
    Local(local::Config),
}

impl Backend {
    /// Sends `req` and reports the reply as it arrives (see [`anthropic::stream`]).
    /// Blocking.
    pub fn stream(
        &self,
        req: &anthropic::Request,
        cancel: &AtomicBool,
        on_event: impl FnMut(anthropic::Event),
    ) {
        match self {
            Backend::Claude(config) => anthropic::stream(config, req, cancel, on_event),
            Backend::Local(config) => local::stream(config, req, cancel, on_event),
        }
    }

    pub fn is_local(&self) -> bool {
        matches!(self, Backend::Local(_))
    }

    /// What to call it in a sentence: "Claude" or "the local AI".
    pub fn name(&self) -> &'static str {
        match self {
            Backend::Claude(_) => "Claude",
            Backend::Local(_) => "the local AI",
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn provider_ids_compare() {
        assert_eq!(ProviderId("a".into()), ProviderId("a".into()));
        assert_ne!(Role::Tutor, Role::PartChat);
        let local = Backend::Local(local::Config::new("", "llama3.2"));
        assert!(local.is_local());
        assert_eq!(local.name(), "the local AI");
        assert_eq!(
            Backend::Claude(anthropic::Config::new("k")).name(),
            "Claude"
        );
    }
}
