use crate::embed::is_false;
use crate::ids::{ApplicationId, ChannelId, InteractionId, UserId};
use crate::oauth::ShownApplication;
use serde::{Deserialize, Serialize};

pub const PERSONAL_APPS_MAX: i64 = 50;
pub const PERSONAL_FOLLOWUPS_MAX: usize = 5;
pub const INTERFACE_LOCALE: &str = "fr";

pub const USER_APPLICATIONS_UPDATE: &str = "USER_APPLICATIONS_UPDATE";
pub const INTERACTION_REFUSED: &str = "INTERACTION_REFUSED";

pub const PERSONAL_ANSWER_REFUSED_CODE: i32 = 40196;
pub const PERSONAL_ANSWER_REFUSED: &str =
    "this answer was not delivered: the person who ran the command was told why";
pub const PERSONAL_INSTALL_REFUSED_CODE: i32 = 40197;
pub const PERSONAL_INSTALL_REFUSED: &str =
    "this application cannot be installed for a person right now";
pub const PERSONAL_APPS_FULL_CODE: i32 = 40198;
pub const PERSONAL_APPS_FULL: &str =
    "this account already installed 50 applications: remove one first";
pub const PERSONAL_CONTROLS_CODE: i32 = 40199;
pub const PERSONAL_CONTROLS: &str =
    "only the person who ran this command can use the buttons and menus of its answer";

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct PersonalInstallPreview {
    pub account_id: UserId,
    pub verified: bool,
    #[serde(default, skip_serializing_if = "is_false")]
    pub installed: bool,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct InstallForSelfRequest {
    pub application_id: ApplicationId,
    pub account_id: UserId,
    pub shown: ShownApplication,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct PersonalApplication {
    pub application_id: ApplicationId,
    pub bot_user_id: UserId,
    pub name: String,
    #[serde(default)]
    pub description: String,
    #[serde(default)]
    pub icon_url: Option<String>,
    pub verified: bool,
    pub command_count: u32,
    pub installed_at: i64,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct ExportedPersonalApplication {
    pub application_id: ApplicationId,
    pub name: String,
    pub installed_at: i64,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum AnswerRefusal {
    Automod,
    Permissions,
    TimedOut,
    Slowmode,
    Participation,
    Conversation,
    Files,
    Other,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct InteractionRefused {
    pub interaction_id: InteractionId,
    pub application_id: ApplicationId,
    pub channel_id: ChannelId,
    pub reason: AnswerRefusal,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub detail: Option<String>,
}
