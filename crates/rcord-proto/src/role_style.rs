use serde::{Deserialize, Serialize};

pub const ROLE_STYLE_COLORS: &str =
    "a gradient role needs color and color_secondary, a holographic role needs color";

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum RoleStyle {
    #[default]
    Solid,
    Gradient,
    Holographic,
}

impl RoleStyle {
    pub const ALL: [Self; 3] = [Self::Solid, Self::Gradient, Self::Holographic];

    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Solid => "solid",
            Self::Gradient => "gradient",
            Self::Holographic => "holographic",
        }
    }

    pub fn parse(raw: &str) -> Option<Self> {
        Self::ALL.into_iter().find(|style| style.as_str() == raw)
    }

    pub fn is_solid(&self) -> bool {
        *self == Self::Solid
    }
}

pub fn painted(
    color: u32,
    secondary: Option<u32>,
    style: RoleStyle,
) -> Option<(Option<u32>, RoleStyle)> {
    match style {
        RoleStyle::Solid => Some((None, RoleStyle::Solid)),
        RoleStyle::Gradient if color != 0 && secondary.is_some() => Some((secondary, style)),
        RoleStyle::Holographic if color != 0 => Some((None, style)),
        _ => None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_style_keeps_only_the_colors_it_shows() {
        assert_eq!(
            painted(1, Some(2), RoleStyle::Solid),
            Some((None, RoleStyle::Solid))
        );
        assert_eq!(
            painted(1, Some(2), RoleStyle::Gradient),
            Some((Some(2), RoleStyle::Gradient))
        );
        assert_eq!(
            painted(1, Some(2), RoleStyle::Holographic),
            Some((None, RoleStyle::Holographic))
        );
        assert_eq!(painted(1, None, RoleStyle::Gradient), None);
        assert_eq!(painted(0, Some(2), RoleStyle::Gradient), None);
        assert_eq!(painted(0, None, RoleStyle::Holographic), None);
        for style in RoleStyle::ALL {
            assert_eq!(RoleStyle::parse(style.as_str()), Some(style));
        }
        assert_eq!(RoleStyle::parse("rainbow"), None);
    }
}
