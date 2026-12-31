use bitflags::bitflags;
use serde::{Deserialize, Deserializer, Serialize, Serializer};

bitflags! {
    #[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
    pub struct Permissions: u64 {
        const VIEW_CHANNEL      = 1 << 0;
        const SEND_MESSAGES     = 1 << 1;
        const MANAGE_MESSAGES   = 1 << 2;
        const CONNECT           = 1 << 3;
        const SPEAK             = 1 << 4;
        const MUTE_MEMBERS      = 1 << 5;
        const MOVE_MEMBERS      = 1 << 6;
        const MANAGE_CHANNELS   = 1 << 7;
        const MANAGE_GUILD      = 1 << 8;
        const KICK_MEMBERS      = 1 << 9;
        const BAN_MEMBERS       = 1 << 10;
        const ADMINISTRATOR     = 1 << 11;
        const ATTACH_FILES      = 1 << 12;
        const ADD_REACTIONS     = 1 << 13;
        const STREAM            = 1 << 14;
        const MENTION_EVERYONE  = 1 << 15;
        const DEAFEN_MEMBERS    = 1 << 16;
        const MODERATE_MEMBERS  = 1 << 17;
        const VIEW_AUDIT_LOG    = 1 << 18;
        const PRIORITY_SPEAKER  = 1 << 19;
        const MANAGE_WEBHOOKS   = 1 << 20;
        const MANAGE_NICKNAMES  = 1 << 21;
        const MANAGE_ROLES      = 1 << 22;
        const USE_SOUNDBOARD    = 1 << 23;
        const USE_EXTERNAL_APPS = 1 << 24;
    }
}

impl Permissions {
    pub fn moderation() -> Self {
        Self::MANAGE_MESSAGES | Self::KICK_MEMBERS | Self::BAN_MEMBERS | Self::MODERATE_MEMBERS
    }

    pub fn moderates(self) -> bool {
        self.contains(Self::ADMINISTRATOR) || self.intersects(Self::moderation())
    }

    pub fn everyone_default() -> Self {
        Self::VIEW_CHANNEL
            | Self::SEND_MESSAGES
            | Self::CONNECT
            | Self::SPEAK
            | Self::ATTACH_FILES
            | Self::ADD_REACTIONS
            | Self::USE_SOUNDBOARD
            | Self::USE_EXTERNAL_APPS
    }

    pub fn channel_scoped() -> Self {
        Self::VIEW_CHANNEL
            | Self::SEND_MESSAGES
            | Self::MANAGE_MESSAGES
            | Self::CONNECT
            | Self::SPEAK
            | Self::MUTE_MEMBERS
            | Self::DEAFEN_MEMBERS
            | Self::MOVE_MEMBERS
            | Self::ATTACH_FILES
            | Self::ADD_REACTIONS
            | Self::STREAM
            | Self::MENTION_EVERYONE
            | Self::PRIORITY_SPEAKER
            | Self::MANAGE_ROLES
            | Self::USE_SOUNDBOARD
            | Self::USE_EXTERNAL_APPS
    }

    pub fn with_overwrite(self, allow: Self, deny: Self) -> Self {
        (self - deny) | allow
    }

    pub fn grants(self, required: Self) -> bool {
        self.contains(Self::ADMINISTRATOR) || self.contains(required)
    }
}

impl Serialize for Permissions {
    fn serialize<S: Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        serializer.serialize_u64(self.bits())
    }
}

impl<'de> Deserialize<'de> for Permissions {
    fn deserialize<D: Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        let bits = u64::deserialize(deserializer)?;
        Ok(Self::from_bits_truncate(bits))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn admin_grants_all() {
        assert!(Permissions::ADMINISTRATOR.grants(Permissions::BAN_MEMBERS));
    }

    #[test]
    fn overwrites_deny_first_then_allow() {
        let base = Permissions::everyone_default();
        let muted = base.with_overwrite(Permissions::empty(), Permissions::SEND_MESSAGES);
        assert!(!muted.grants(Permissions::SEND_MESSAGES));
        assert!(muted.grants(Permissions::VIEW_CHANNEL));
        let both = base.with_overwrite(Permissions::SEND_MESSAGES, Permissions::SEND_MESSAGES);
        assert!(both.grants(Permissions::SEND_MESSAGES));
        let promoted = base.with_overwrite(Permissions::MANAGE_MESSAGES, Permissions::empty());
        assert!(promoted.grants(Permissions::MANAGE_MESSAGES));
        assert!(base.grants(Permissions::ADD_REACTIONS));
    }

    #[test]
    fn guild_wide_rights_are_not_channel_scoped() {
        let scoped = Permissions::channel_scoped();
        assert!(scoped.contains(Permissions::everyone_default()));
        assert!(scoped.contains(Permissions::MENTION_EVERYONE));
        assert!(!Permissions::everyone_default().contains(Permissions::MENTION_EVERYONE));
        assert_eq!(Permissions::MENTION_EVERYONE.bits(), 32_768);
        for guild_wide in [
            Permissions::ADMINISTRATOR,
            Permissions::MANAGE_GUILD,
            Permissions::MANAGE_CHANNELS,
            Permissions::KICK_MEMBERS,
            Permissions::BAN_MEMBERS,
            Permissions::MODERATE_MEMBERS,
            Permissions::VIEW_AUDIT_LOG,
            Permissions::MANAGE_WEBHOOKS,
        ] {
            assert!(!scoped.intersects(guild_wide));
        }
    }

    #[test]
    fn moderation_rights_have_stable_bits_and_stay_out_of_the_defaults() {
        assert_eq!(Permissions::MODERATE_MEMBERS.bits(), 131_072);
        assert_eq!(Permissions::VIEW_AUDIT_LOG.bits(), 262_144);
        assert!(!Permissions::everyone_default().moderates());
        assert!(Permissions::ADMINISTRATOR.moderates());
        assert!(Permissions::MANAGE_MESSAGES.moderates());
        assert!(Permissions::MODERATE_MEMBERS.moderates());
        assert!(!Permissions::VIEW_AUDIT_LOG.moderates());
        assert!(!Permissions::everyone_default().intersects(
            Permissions::KICK_MEMBERS
                | Permissions::BAN_MEMBERS
                | Permissions::MODERATE_MEMBERS
                | Permissions::VIEW_AUDIT_LOG
        ));
    }

    #[test]
    fn priority_speaker_is_a_channel_scoped_right_outside_the_defaults() {
        assert_eq!(Permissions::PRIORITY_SPEAKER.bits(), 524_288);
        assert!(Permissions::channel_scoped().contains(Permissions::PRIORITY_SPEAKER));
        assert!(!Permissions::everyone_default().contains(Permissions::PRIORITY_SPEAKER));
        assert!(!Permissions::PRIORITY_SPEAKER.moderates());
    }

    #[test]
    fn manage_webhooks_is_a_guild_wide_right_outside_the_defaults() {
        assert_eq!(Permissions::MANAGE_WEBHOOKS.bits(), 1_048_576);
        assert!(!Permissions::everyone_default().contains(Permissions::MANAGE_WEBHOOKS));
        assert!(!Permissions::channel_scoped().contains(Permissions::MANAGE_WEBHOOKS));
        assert!(Permissions::ADMINISTRATOR.grants(Permissions::MANAGE_WEBHOOKS));
    }

    #[test]
    fn manage_nicknames_is_a_guild_wide_right_outside_the_defaults() {
        assert_eq!(Permissions::MANAGE_NICKNAMES.bits(), 2_097_152);
        assert!(!Permissions::everyone_default().contains(Permissions::MANAGE_NICKNAMES));
        assert!(!Permissions::channel_scoped().contains(Permissions::MANAGE_NICKNAMES));
        assert!(!Permissions::MANAGE_NICKNAMES.moderates());
        assert!(Permissions::ADMINISTRATOR.grants(Permissions::MANAGE_NICKNAMES));
    }

    #[test]
    fn manage_roles_is_a_channel_scoped_right_outside_the_defaults() {
        assert_eq!(Permissions::MANAGE_ROLES.bits(), 4_194_304);
        assert!(Permissions::channel_scoped().contains(Permissions::MANAGE_ROLES));
        assert!(!Permissions::everyone_default().contains(Permissions::MANAGE_ROLES));
        assert!(!Permissions::MANAGE_ROLES.moderates());
        assert!(Permissions::ADMINISTRATOR.grants(Permissions::MANAGE_ROLES));
        assert_eq!(Permissions::all().bits(), (1 << 25) - 1);
    }

    #[test]
    fn soundboard_is_a_default_channel_scoped_right() {
        assert_eq!(Permissions::USE_SOUNDBOARD.bits(), 8_388_608);
        assert!(Permissions::everyone_default().contains(Permissions::USE_SOUNDBOARD));
        assert!(Permissions::channel_scoped().contains(Permissions::USE_SOUNDBOARD));
        assert!(!Permissions::USE_SOUNDBOARD.moderates());
    }

    #[test]
    fn external_apps_are_a_default_channel_scoped_right() {
        assert_eq!(Permissions::USE_EXTERNAL_APPS.bits(), 16_777_216);
        assert!(Permissions::everyone_default().contains(Permissions::USE_EXTERNAL_APPS));
        assert!(Permissions::channel_scoped().contains(Permissions::USE_EXTERNAL_APPS));
        assert!(!Permissions::USE_EXTERNAL_APPS.moderates());
        assert!(Permissions::ADMINISTRATOR.grants(Permissions::USE_EXTERNAL_APPS));
    }
}
