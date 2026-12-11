use crate::full_profile::ProfileTheme;
use crate::identity::{EntranceSound, EntranceSoundChoice};
use crate::ids::{GuildId, UserId};
use crate::patch::nullable;
use serde::{Deserialize, Serialize};

pub const GUILD_NICK_MAX_CHARS: usize = 32;
pub const GUILD_BIO_MAX_CHARS: usize = 190;
pub const BANNER_MAX_BYTES: usize = 10 * 1024 * 1024;
pub const BANNER_MAX_WIDTH: u32 = 960;
pub const BANNER_MAX_HEIGHT: u32 = 540;
pub const GUILD_ICON_MAX_EDGE: u32 = 256;
pub const GUILD_MEMBER_PROFILE_UPDATE: &str = "GUILD_MEMBER_PROFILE_UPDATE";
pub const AVATAR_STILL_EDGE: u32 = 512;
pub const BANNER_CROP_WIDTH: u32 = 960;
pub const BANNER_CROP_HEIGHT: u32 = 384;
pub const CROP_FIELDS: [&str; 4] = ["crop_x", "crop_y", "crop_w", "crop_h"];
pub const ROTATION_FIELD: &str = "rotation";
pub const CROP_FIELD_MAX_BYTES: usize = 32;
const CROP_SLACK: f64 = 1e-6;

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct GuildMemberProfile {
    pub guild_id: GuildId,
    pub user_id: UserId,
    #[serde(default)]
    pub nick: Option<String>,
    #[serde(default)]
    pub avatar_url: Option<String>,
    #[serde(default)]
    pub bio: Option<String>,
    #[serde(default)]
    pub accent_color: Option<u32>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub theme: Option<ProfileTheme>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub avatar_decoration: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub profile_effect: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub nameplate: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub entrance_sound: Option<EntranceSound>,
}

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct UpdateGuildProfileRequest {
    #[serde(
        default,
        deserialize_with = "nullable",
        skip_serializing_if = "Option::is_none"
    )]
    pub nick: Option<Option<String>>,
    #[serde(
        default,
        deserialize_with = "nullable",
        skip_serializing_if = "Option::is_none"
    )]
    pub bio: Option<Option<String>>,
    #[serde(
        default,
        deserialize_with = "nullable",
        skip_serializing_if = "Option::is_none"
    )]
    pub accent_color: Option<Option<u32>>,
    #[serde(
        default,
        deserialize_with = "nullable",
        skip_serializing_if = "Option::is_none"
    )]
    pub theme: Option<Option<ProfileTheme>>,
    #[serde(
        default,
        deserialize_with = "nullable",
        skip_serializing_if = "Option::is_none"
    )]
    pub avatar_decoration: Option<Option<String>>,
    #[serde(
        default,
        deserialize_with = "nullable",
        skip_serializing_if = "Option::is_none"
    )]
    pub profile_effect: Option<Option<String>>,
    #[serde(
        default,
        deserialize_with = "nullable",
        skip_serializing_if = "Option::is_none"
    )]
    pub nameplate: Option<Option<String>>,
    #[serde(
        default,
        deserialize_with = "nullable",
        skip_serializing_if = "Option::is_none"
    )]
    pub entrance_sound: Option<Option<EntranceSoundChoice>>,
}

impl UpdateGuildProfileRequest {
    pub fn is_empty(&self) -> bool {
        self.nick.is_none()
            && self.bio.is_none()
            && self.accent_color.is_none()
            && self.theme.is_none()
            && self.avatar_decoration.is_none()
            && self.profile_effect.is_none()
            && self.nameplate.is_none()
            && self.entrance_sound.is_none()
    }

    pub fn only_entrance_sound(&self) -> bool {
        self.entrance_sound.is_some()
            && Self {
                entrance_sound: None,
                ..self.clone()
            }
            .is_empty()
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum CropIssue {
    Incomplete,
    Rectangle,
    Rotation,
}

impl CropIssue {
    pub fn message(self) -> &'static str {
        match self {
            Self::Incomplete => "crop_x, crop_y, crop_w and crop_h go together",
            Self::Rectangle => {
                "crop_x, crop_y, crop_w and crop_h must be numbers from 0 to 1 that describe a non-empty rectangle inside the image"
            }
            Self::Rotation => "rotation must be 0, 90, 180 or 270",
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct ImageCrop {
    pub x: f64,
    pub y: f64,
    pub w: f64,
    pub h: f64,
    pub rotation: u16,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct CropRegion {
    pub width: u32,
    pub height: u32,
    pub left: u32,
    pub top: u32,
    pub crop_width: u32,
    pub crop_height: u32,
}

fn unit(raw: &str) -> Option<f64> {
    let trimmed = raw.trim();
    if trimmed.is_empty()
        || trimmed.len() > CROP_FIELD_MAX_BYTES
        || !trimmed
            .bytes()
            .all(|byte| byte.is_ascii_digit() || byte == b'.')
    {
        return None;
    }
    trimmed
        .parse::<f64>()
        .ok()
        .filter(|value| value.is_finite() && (0.0..=1.0 + CROP_SLACK).contains(value))
}

fn edge(start: f64, length: f64, side: u32) -> (u32, u32) {
    let side_f = f64::from(side);
    let first = ((start * side_f).round() as u32).min(side.saturating_sub(1));
    let last = (((start + length) * side_f).round() as u32).clamp(first + 1, side);
    (first, last - first)
}

impl ImageCrop {
    pub fn parse(fields: &[(String, String)]) -> Result<Option<ImageCrop>, CropIssue> {
        let value = |name: &str| {
            fields
                .iter()
                .rev()
                .find(|(field, _)| field == name)
                .map(|(_, raw)| raw.as_str())
        };
        let rotation = match value(ROTATION_FIELD) {
            None => 0,
            Some(raw) => match raw.trim() {
                "0" => 0,
                "90" => 90,
                "180" => 180,
                "270" => 270,
                _ => return Err(CropIssue::Rotation),
            },
        };
        let parts: Vec<Option<&str>> = CROP_FIELDS.iter().map(|name| value(name)).collect();
        if parts.iter().all(Option::is_none) {
            return Ok((rotation != 0).then_some(ImageCrop {
                x: 0.0,
                y: 0.0,
                w: 1.0,
                h: 1.0,
                rotation,
            }));
        }
        let [Some(x), Some(y), Some(w), Some(h)] = [parts[0], parts[1], parts[2], parts[3]] else {
            return Err(CropIssue::Incomplete);
        };
        let crop = ImageCrop {
            x: unit(x).ok_or(CropIssue::Rectangle)?,
            y: unit(y).ok_or(CropIssue::Rectangle)?,
            w: unit(w).ok_or(CropIssue::Rectangle)?,
            h: unit(h).ok_or(CropIssue::Rectangle)?,
            rotation,
        };
        if crop.is_valid() {
            Ok(Some(crop))
        } else {
            Err(CropIssue::Rectangle)
        }
    }

    pub fn is_valid(self) -> bool {
        let finite = [self.x, self.y, self.w, self.h]
            .iter()
            .all(|value| value.is_finite());
        finite
            && matches!(self.rotation, 0 | 90 | 180 | 270)
            && self.x >= 0.0
            && self.y >= 0.0
            && self.w > 0.0
            && self.h > 0.0
            && self.x + self.w <= 1.0 + CROP_SLACK
            && self.y + self.h <= 1.0 + CROP_SLACK
    }

    pub fn rotated(self, width: u32, height: u32) -> (u32, u32) {
        if self.rotation == 90 || self.rotation == 270 {
            (height, width)
        } else {
            (width, height)
        }
    }

    pub fn region(self, width: u32, height: u32) -> CropRegion {
        let (width, height) = self.rotated(width.max(1), height.max(1));
        let (left, crop_width) = edge(self.x, self.w, width);
        let (top, crop_height) = edge(self.y, self.h, height);
        CropRegion {
            width,
            height,
            left,
            top,
            crop_width,
            crop_height,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::ids::Snowflake;
    use serde_json::json;

    #[test]
    fn profile_patches_tell_absent_fields_from_cleared_ones() {
        let patch: UpdateGuildProfileRequest =
            serde_json::from_value(json!({ "nick": "Capitaine", "bio": null })).expect("patch");
        assert_eq!(patch.nick, Some(Some("Capitaine".into())));
        assert_eq!(patch.bio, Some(None));
        assert_eq!(patch.accent_color, None);
        assert!(!patch.is_empty());
        assert!(UpdateGuildProfileRequest::default().is_empty());
    }

    #[test]
    fn profiles_serialize_with_string_identifiers() {
        let profile = GuildMemberProfile {
            guild_id: Snowflake::from_u64(3),
            user_id: Snowflake::from_u64(4),
            nick: Some("Capitaine".into()),
            avatar_url: None,
            bio: None,
            accent_color: None,
            theme: None,
            avatar_decoration: None,
            profile_effect: None,
            nameplate: None,
            entrance_sound: None,
        };
        let value = serde_json::to_value(&profile).expect("json");
        assert_eq!(value["nick"], json!("Capitaine"));
        assert_eq!(value["guild_id"], json!("3"));
        assert_eq!(value["user_id"], json!("4"));
        assert_eq!(value["accent_color"], json!(null));
        assert!(value.get("avatar_decoration").is_none());
    }

    fn fields(pairs: &[(&str, &str)]) -> Vec<(String, String)> {
        pairs
            .iter()
            .map(|(name, value)| ((*name).to_string(), (*value).to_string()))
            .collect()
    }

    fn region(crop: &[(&str, &str)], width: u32, height: u32) -> CropRegion {
        ImageCrop::parse(&fields(crop))
            .expect("valid crop")
            .expect("a crop")
            .region(width, height)
    }

    #[test]
    fn crops_rotate_first_then_cut_a_rectangle_of_the_turned_image() {
        let quarter = [
            ("crop_x", "0.25"),
            ("crop_y", "0.1"),
            ("crop_w", "0.5"),
            ("crop_h", "0.5"),
        ];
        assert_eq!(
            region(&quarter, 400, 300),
            CropRegion {
                width: 400,
                height: 300,
                left: 100,
                top: 30,
                crop_width: 200,
                crop_height: 150,
            }
        );
        let turned = [
            ("crop_x", "0.1"),
            ("crop_y", "0.25"),
            ("crop_w", "0.8"),
            ("crop_h", "0.5"),
            ("rotation", "90"),
        ];
        assert_eq!(
            region(&turned, 400, 300),
            CropRegion {
                width: 300,
                height: 400,
                left: 30,
                top: 100,
                crop_width: 240,
                crop_height: 200,
            }
        );
        let upside = [
            ("crop_x", "0"),
            ("crop_y", "0"),
            ("crop_w", "1"),
            ("crop_h", "1"),
            ("rotation", "180"),
        ];
        assert_eq!(region(&upside, 7, 5).crop_width, 7);
        let edge = [
            ("crop_x", "0.9"),
            ("crop_y", "0.9"),
            ("crop_w", "0.1000001"),
            ("crop_h", "0.1"),
            ("rotation", "270"),
        ];
        let tail = region(&edge, 10, 20);
        assert_eq!((tail.width, tail.height), (20, 10));
        assert_eq!(
            (tail.left, tail.top, tail.crop_width, tail.crop_height),
            (18, 9, 2, 1)
        );
        let tiny = region(
            &[
                ("crop_x", "0.5"),
                ("crop_y", "0.5"),
                ("crop_w", "0.0001"),
                ("crop_h", "0.0001"),
            ],
            3,
            3,
        );
        assert_eq!((tiny.crop_width, tiny.crop_height), (1, 1));
    }

    #[test]
    fn crop_fields_are_strict() {
        assert_eq!(ImageCrop::parse(&[]), Ok(None));
        assert_eq!(
            ImageCrop::parse(&fields(&[("rotation", "90")])),
            Ok(Some(ImageCrop {
                x: 0.0,
                y: 0.0,
                w: 1.0,
                h: 1.0,
                rotation: 90,
            }))
        );
        assert_eq!(ImageCrop::parse(&fields(&[("rotation", "0")])), Ok(None));
        assert_eq!(
            ImageCrop::parse(&fields(&[("rotation", "45")])),
            Err(CropIssue::Rotation)
        );
        assert_eq!(
            ImageCrop::parse(&fields(&[("crop_x", "0.1"), ("crop_y", "0.1")])),
            Err(CropIssue::Incomplete)
        );
        for bad in [
            [
                ("crop_x", "-0.1"),
                ("crop_y", "0"),
                ("crop_w", "0.5"),
                ("crop_h", "0.5"),
            ],
            [
                ("crop_x", "0.6"),
                ("crop_y", "0"),
                ("crop_w", "0.5"),
                ("crop_h", "0.5"),
            ],
            [
                ("crop_x", "0"),
                ("crop_y", "0"),
                ("crop_w", "0"),
                ("crop_h", "0.5"),
            ],
            [
                ("crop_x", "NaN"),
                ("crop_y", "0"),
                ("crop_w", "0.5"),
                ("crop_h", "0.5"),
            ],
            [
                ("crop_x", "1e-3"),
                ("crop_y", "0"),
                ("crop_w", "0.5"),
                ("crop_h", "0.5"),
            ],
            [
                ("crop_x", "https://example.org/a.png"),
                ("crop_y", "0"),
                ("crop_w", "0.5"),
                ("crop_h", "0.5"),
            ],
            [
                ("crop_x", "0"),
                ("crop_y", "0"),
                ("crop_w", "1.5"),
                ("crop_h", "0.5"),
            ],
        ] {
            assert_eq!(
                ImageCrop::parse(&fields(&bad)),
                Err(CropIssue::Rectangle),
                "{bad:?}"
            );
        }
    }

    #[test]
    fn member_profile_patches_carry_cosmetic_overrides() {
        let patch: UpdateGuildProfileRequest = serde_json::from_value(json!({
            "theme": { "primary": "#112233", "accent": 4_473_924 },
            "avatar_decoration": null
        }))
        .expect("patch");
        assert_eq!(
            patch.theme,
            Some(Some(ProfileTheme {
                primary: 0x11_22_33,
                accent: 0x44_44_44
            }))
        );
        assert_eq!(patch.avatar_decoration, Some(None));
        assert_eq!(patch.profile_effect, None);
        assert!(!patch.is_empty());
        assert!(serde_json::from_value::<UpdateGuildProfileRequest>(json!({
            "theme": { "primary": "url(https://example.org/x)", "accent": 0 }
        }))
        .is_err());
    }
}
