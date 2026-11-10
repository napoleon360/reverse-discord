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
    }
}

impl Permissions {
    pub fn everyone_default() -> Self {
        Self::VIEW_CHANNEL | Self::SEND_MESSAGES | Self::CONNECT | Self::SPEAK | Self::ATTACH_FILES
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
}
