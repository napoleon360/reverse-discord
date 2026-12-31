use serde::{Deserialize, Serialize};

#[derive(Clone, Copy, Debug, Serialize, Deserialize, PartialEq, Eq, PartialOrd, Ord)]
#[serde(rename_all = "snake_case")]
pub enum AudioIssue {
    Refused,
    Busy,
    Unsupported,
    Timeout,
    Inseparable,
    Failed,
}
