use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum DecisionState {
    Keep,
    Remove,
    #[default]
    Undecided,
}

impl DecisionState {
    pub fn as_str(self) -> &'static str {
        match self {
            DecisionState::Keep => "keep",
            DecisionState::Remove => "remove",
            DecisionState::Undecided => "undecided",
        }
    }
}
