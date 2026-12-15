use crate::gateway::PresenceStatus;
use crate::ids::{ChannelId, GuildId, Snowflake};
use crate::preferences::{NotificationLevel, NotificationScope, NotificationSetting, UserSettings};
use serde::{Deserialize, Serialize};
use unicode_segmentation::UnicodeSegmentation;

pub const PUSH_ENDPOINT_MAX_CHARS: usize = 1024;
pub const PUSH_SUBSCRIPTIONS_PER_USER: usize = 10;
pub const PUSH_ENDPOINT_REFUSED_CODE: i32 = 40075;
pub const PUSH_KEY_REFUSED_CODE: i32 = 40076;
pub const PUSH_TITLE_MAX_CHARS: usize = 80;
pub const PUSH_BODY_MAX_CHARS: usize = 180;
pub const PUSH_TTL_SECS: u32 = 3_600;
pub const PUSH_UA_KEY_BYTES: usize = 65;
pub const PUSH_AUTH_BYTES: usize = 16;

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct VapidPublicKey {
    pub public_key: String,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct PushSubscriptionKeys {
    pub p256dh: String,
    pub auth: String,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct PushSubscribeRequest {
    pub endpoint: String,
    pub keys: PushSubscriptionKeys,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct PushUnsubscribeRequest {
    pub endpoint: String,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct PushSubscribed {
    pub subscriptions: usize,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct PushPayload {
    pub title: String,
    pub body: String,
    pub url: String,
    pub tag: String,
    #[serde(default, skip_serializing_if = "crate::embed::is_false")]
    pub vip: bool,
    #[serde(default, skip_serializing_if = "crate::embed::is_false")]
    pub silent: bool,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum NotifyContext {
    Dm {
        dm_id: ChannelId,
        silent: bool,
    },
    Channel {
        guild_id: Option<GuildId>,
        channel_id: ChannelId,
        personal: bool,
        role: bool,
        everyone: bool,
        silent: bool,
    },
}

impl NotifyContext {
    const fn silent(&self) -> bool {
        match self {
            Self::Dm { silent, .. } | Self::Channel { silent, .. } => *silent,
        }
    }

    const fn directly_addressed(&self) -> bool {
        match self {
            Self::Dm { .. } => true,
            Self::Channel { personal, .. } => *personal,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum NotifyDecision {
    Silent,
    Normal,
    Vip,
}

impl NotifyDecision {
    pub const fn delivers(self) -> bool {
        !matches!(self, Self::Silent)
    }
}

fn find_setting(
    settings: &UserSettings,
    scope: NotificationScope,
    scope_id: Option<Snowflake>,
) -> Option<&NotificationSetting> {
    let scope_id = match scope {
        NotificationScope::Global => None,
        _ => scope_id,
    };
    settings
        .notifications
        .iter()
        .find(|entry| entry.scope == scope && entry.scope_id == scope_id)
}

fn is_muted(setting: Option<&NotificationSetting>, now: i64) -> bool {
    setting.is_some_and(|setting| setting.muted_until.is_some_and(|until| until > now))
}

fn passes_settings(settings: &UserSettings, context: &NotifyContext, now: i64) -> bool {
    let global = find_setting(settings, NotificationScope::Global, None);
    if is_muted(global, now) {
        return false;
    }
    let NotifyContext::Channel {
        guild_id,
        channel_id,
        personal,
        role,
        everyone,
        ..
    } = *context
    else {
        if let NotifyContext::Dm { dm_id, .. } = *context {
            if is_muted(
                find_setting(settings, NotificationScope::Dm, Some(dm_id)),
                now,
            ) {
                return false;
            }
        }
        return global.is_none_or(|global| global.level != NotificationLevel::Nothing);
    };
    let guild = guild_id.and_then(|id| find_setting(settings, NotificationScope::Guild, Some(id)));
    let channel = find_setting(settings, NotificationScope::Channel, Some(channel_id));
    if is_muted(guild, now) || is_muted(channel, now) {
        return false;
    }
    let decisive = channel.or(guild).or(global);
    let level = decisive.map_or(NotificationLevel::Mentions, |setting| setting.level);
    let suppress = decisive.is_some_and(|setting| setting.suppress_everyone);
    match level {
        NotificationLevel::Nothing => false,
        NotificationLevel::All => true,
        NotificationLevel::Mentions => personal || role || (everyone && !suppress),
    }
}

pub fn notification_decision(
    settings: &UserSettings,
    status: PresenceStatus,
    context: &NotifyContext,
    now: i64,
    close_friend: bool,
) -> NotifyDecision {
    if context.silent() {
        return NotifyDecision::Silent;
    }
    if status == PresenceStatus::Dnd {
        if !close_friend || !settings.ui.dnd_allow_close_friends || !context.directly_addressed() {
            return NotifyDecision::Silent;
        }
        return if passes_settings(settings, context, now) {
            NotifyDecision::Vip
        } else {
            NotifyDecision::Silent
        };
    }
    if passes_settings(settings, context, now) {
        NotifyDecision::Normal
    } else {
        NotifyDecision::Silent
    }
}

pub fn friend_alert_allowed(settings: &UserSettings, status: PresenceStatus, now: i64) -> bool {
    if status == PresenceStatus::Dnd || !settings.ui.friend_online_alerts {
        return false;
    }
    let global = find_setting(settings, NotificationScope::Global, None);
    !is_muted(global, now) && global.is_none_or(|global| global.level != NotificationLevel::Nothing)
}

pub fn clipped(text: &str, max: usize) -> String {
    let flat = text.split_whitespace().collect::<Vec<_>>().join(" ");
    if flat.chars().count() <= max {
        return flat;
    }
    let room = max.saturating_sub(1);
    let mut kept = String::new();
    let mut used = 0;
    for grapheme in flat.graphemes(true) {
        let width = grapheme.chars().count();
        if used + width > room {
            break;
        }
        kept.push_str(grapheme);
        used += width;
    }
    let mut kept = kept.trim_end().to_string();
    kept.push('…');
    kept
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn friend_alerts_follow_do_not_disturb_the_switch_and_the_global_mute() {
        let mut settings = UserSettings::default();
        assert!(friend_alert_allowed(&settings, PresenceStatus::Online, 100));
        assert!(friend_alert_allowed(
            &settings,
            PresenceStatus::Offline,
            100
        ));
        assert!(!friend_alert_allowed(&settings, PresenceStatus::Dnd, 100));
        settings.notifications.push(setting(
            NotificationScope::Global,
            None,
            NotificationLevel::Mentions,
            Some(200),
        ));
        assert!(!friend_alert_allowed(
            &settings,
            PresenceStatus::Online,
            100
        ));
        assert!(friend_alert_allowed(&settings, PresenceStatus::Online, 300));
        settings.notifications[0].level = NotificationLevel::Nothing;
        assert!(!friend_alert_allowed(&settings, PresenceStatus::Idle, 300));
        settings.notifications.clear();
        settings.ui.friend_online_alerts = false;
        assert!(!friend_alert_allowed(
            &settings,
            PresenceStatus::Online,
            100
        ));
    }

    const GUILD: GuildId = Snowflake::from_u64(10);
    const CHANNEL: ChannelId = Snowflake::from_u64(20);
    const DM: ChannelId = Snowflake::from_u64(30);

    fn setting(
        scope: NotificationScope,
        scope_id: Option<Snowflake>,
        level: NotificationLevel,
        muted_until: Option<i64>,
    ) -> NotificationSetting {
        NotificationSetting {
            scope,
            scope_id,
            level,
            muted_until,
            suppress_everyone: false,
        }
    }

    fn channel(personal: bool, everyone: bool, silent: bool) -> NotifyContext {
        NotifyContext::Channel {
            guild_id: Some(GUILD),
            channel_id: CHANNEL,
            personal,
            role: false,
            everyone,
            silent,
        }
    }

    #[test]
    fn the_rule_mirrors_the_interface_case_table() {
        let defaults = UserSettings::default();
        let online = PresenceStatus::Online;
        let dm = NotifyContext::Dm {
            dm_id: DM,
            silent: false,
        };
        assert_eq!(
            notification_decision(&defaults, online, &dm, 100, false),
            NotifyDecision::Normal
        );
        assert_eq!(
            notification_decision(
                &defaults,
                online,
                &NotifyContext::Dm {
                    dm_id: DM,
                    silent: true
                },
                100,
                false
            ),
            NotifyDecision::Silent
        );
        assert_eq!(
            notification_decision(&defaults, online, &channel(false, false, false), 100, false),
            NotifyDecision::Silent
        );
        assert_eq!(
            notification_decision(&defaults, online, &channel(true, false, false), 100, false),
            NotifyDecision::Normal
        );
        assert_eq!(
            notification_decision(&defaults, online, &channel(true, false, true), 100, false),
            NotifyDecision::Silent
        );
        assert_eq!(
            notification_decision(&defaults, online, &channel(false, true, false), 100, false),
            NotifyDecision::Normal
        );
        assert_eq!(
            notification_decision(&defaults, PresenceStatus::Dnd, &dm, 100, false),
            NotifyDecision::Silent
        );
        assert_eq!(
            notification_decision(&defaults, PresenceStatus::Dnd, &dm, 100, true),
            NotifyDecision::Vip
        );
        assert_eq!(
            notification_decision(
                &defaults,
                PresenceStatus::Dnd,
                &channel(false, true, false),
                100,
                true
            ),
            NotifyDecision::Silent
        );
    }

    #[test]
    fn mutes_and_levels_are_honoured_by_scope() {
        let online = PresenceStatus::Online;
        let mut settings = UserSettings::default();
        settings.notifications.push(setting(
            NotificationScope::Guild,
            Some(GUILD),
            NotificationLevel::All,
            None,
        ));
        assert_eq!(
            notification_decision(&settings, online, &channel(false, false, false), 100, false),
            NotifyDecision::Normal
        );
        settings.notifications.push(setting(
            NotificationScope::Channel,
            Some(CHANNEL),
            NotificationLevel::Mentions,
            Some(200),
        ));
        assert_eq!(
            notification_decision(&settings, online, &channel(true, false, false), 100, false),
            NotifyDecision::Silent
        );
        assert_eq!(
            notification_decision(&settings, online, &channel(false, false, false), 300, false),
            NotifyDecision::Silent
        );
        assert_eq!(
            notification_decision(&settings, online, &channel(true, false, false), 300, false),
            NotifyDecision::Normal
        );
        let mut quiet = UserSettings::default();
        quiet.notifications.push(setting(
            NotificationScope::Global,
            None,
            NotificationLevel::Nothing,
            None,
        ));
        assert_eq!(
            notification_decision(
                &quiet,
                online,
                &NotifyContext::Dm {
                    dm_id: DM,
                    silent: false
                },
                100,
                false
            ),
            NotifyDecision::Silent
        );
        let mut hushed = UserSettings::default();
        hushed.notifications.push(setting(
            NotificationScope::Dm,
            Some(DM),
            NotificationLevel::All,
            Some(200),
        ));
        let direct = NotifyContext::Dm {
            dm_id: DM,
            silent: false,
        };
        assert_eq!(
            notification_decision(&hushed, online, &direct, 100, false),
            NotifyDecision::Silent
        );
        assert_eq!(
            notification_decision(&hushed, online, &direct, 300, false),
            NotifyDecision::Normal
        );
        let other = NotifyContext::Dm {
            dm_id: ChannelId::from_u64(99),
            silent: false,
        };
        assert_eq!(
            notification_decision(&hushed, online, &other, 100, false),
            NotifyDecision::Normal
        );
        let mut held = UserSettings::default();
        held.ui.dnd_allow_close_friends = false;
        assert_eq!(
            notification_decision(
                &held,
                PresenceStatus::Dnd,
                &NotifyContext::Dm {
                    dm_id: DM,
                    silent: false
                },
                100,
                true
            ),
            NotifyDecision::Silent
        );
    }

    #[test]
    fn texts_are_flattened_and_clipped() {
        assert_eq!(clipped("  a \n b  ", 10), "a b");
        assert_eq!(clipped("abcdef", 4), "abc…");
        assert_eq!(clipped("abe\u{301}cdef", 4), "ab…");
        assert_eq!(clipped("ab\u{1F469}\u{200D}\u{1F4BB}cd", 5), "ab…");
        assert_eq!(clipped("ab\u{1F1EB}\u{1F1F7}cd", 4), "ab…");
        assert_eq!(
            clipped("ab\u{1F1EB}\u{1F1F7}cd", 5),
            "ab\u{1F1EB}\u{1F1F7}…"
        );
        assert_eq!(clipped("abc de", 5), "abc…");
        let payload = PushPayload {
            title: "t".into(),
            body: "b".into(),
            url: "/channels/@me/1/2".into(),
            tag: "dm-1".into(),
            vip: false,
            silent: false,
        };
        let json = serde_json::to_value(&payload).expect("payload");
        assert!(json.get("vip").is_none());
        assert!(json.get("silent").is_none());
    }
}
