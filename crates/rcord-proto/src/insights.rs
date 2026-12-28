use crate::ids::{ChannelId, GuildId};
use crate::rest::ChannelType;
use serde::{Deserialize, Serialize};

pub const GUILD_INSIGHTS_UPDATE: &str = "GUILD_INSIGHTS_UPDATE";

pub const DAY_SECS: i64 = 86_400;
pub const HOUR_SECS: i64 = 3_600;
pub const INSIGHTS_SMALLEST: i64 = 5;
pub const INSIGHTS_HOUR_STEP: i64 = 5;
pub const INSIGHTS_KEEP_DEFAULT_DAYS: i64 = 180;
pub const INSIGHTS_KEEP_DAYS: [i64; 4] = [30, 90, 180, 365];
pub const INSIGHTS_KEPT_FIRST: i64 = 1;
pub const INSIGHTS_KEPT_WEEK: i64 = 7;
pub const WEEK_HOURS: usize = 168;

const OFFSET_MIN: i64 = -12 * 60;
const OFFSET_MAX: i64 = 14 * 60;
const OFFSET_STEP: i64 = 15;
const OFFSET_CHANGES_MAX: usize = 4;
const OFFSET_CHANGES_APART: i64 = 14 * DAY_SECS;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub enum InsightsRange {
    #[serde(rename = "7d")]
    Week,
    #[default]
    #[serde(rename = "30d")]
    Month,
    #[serde(rename = "90d")]
    Quarter,
}

impl InsightsRange {
    pub const fn days(self) -> i64 {
        match self {
            Self::Week => 7,
            Self::Month => 30,
            Self::Quarter => 90,
        }
    }

    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Week => "7d",
            Self::Month => "30d",
            Self::Quarter => "90d",
        }
    }
}

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct InsightsQuery {
    #[serde(default)]
    pub range: InsightsRange,
    #[serde(default)]
    pub offsets: String,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct InsightsSettings {
    pub guild_id: GuildId,
    pub enabled: bool,
    pub keep_days: i64,
    pub started_at: Option<i64>,
    pub updated_at: i64,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct InsightsNotice {
    pub enabled: bool,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub keep_days: Option<i64>,
}

impl From<InsightsSettings> for InsightsNotice {
    fn from(settings: InsightsSettings) -> Self {
        Self {
            enabled: settings.enabled,
            keep_days: settings.enabled.then_some(settings.keep_days),
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct UpdateInsightsRequest {
    pub enabled: bool,
    pub keep_days: i64,
    pub updated_at: i64,
}

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct InsightsDay {
    pub day: String,
    pub members: i64,
    pub arrivals: i64,
    pub departures: i64,
    pub messages: i64,
    pub active_authors: Option<i64>,
    pub voice_minutes: i64,
    pub voice_users: Option<i64>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct InsightsChannel {
    pub channel_id: ChannelId,
    pub name: String,
    pub kind: ChannelType,
    pub messages: i64,
    pub voice_minutes: i64,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct InsightsOthers {
    pub messages: i64,
    pub voice_minutes: i64,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct InsightsInvite {
    pub vanity: bool,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub code: Option<String>,
    pub arrivals: Option<i64>,
    pub kept_week_percent: Option<i64>,
}

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct InsightsRetention {
    pub first_day_percent: Option<i64>,
    pub week_percent: Option<i64>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct GuildInsights {
    pub settings: InsightsSettings,
    pub manages: bool,
    pub range: InsightsRange,
    pub from: String,
    pub to: String,
    pub smallest: i64,
    pub hour_step: i64,
    pub counted_at: Option<i64>,
    pub members: i64,
    pub days: Vec<InsightsDay>,
    pub retention: InsightsRetention,
    pub channels: Vec<InsightsChannel>,
    pub others: InsightsOthers,
    pub invites: Vec<InsightsInvite>,
    pub hours: Vec<i64>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct GuildInsightsEvent {
    pub guild_id: GuildId,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct ExportedInviteWait {
    pub guild_id: GuildId,
    pub code: String,
    pub day: String,
}

pub fn day_of(at: i64) -> i64 {
    at.div_euclid(DAY_SECS)
}

pub fn day_label(day: i64) -> String {
    let shifted = day + 719_468;
    let era = shifted.div_euclid(146_097);
    let of_era = shifted.rem_euclid(146_097);
    let year_of_era = (of_era - of_era / 1_460 + of_era / 36_524 - of_era / 146_096) / 365;
    let of_year = of_era - (365 * year_of_era + year_of_era / 4 - year_of_era / 100);
    let shifted_month = (5 * of_year + 2) / 153;
    let date = of_year - (153 * shifted_month + 2) / 5 + 1;
    let month = if shifted_month < 10 {
        shifted_month + 3
    } else {
        shifted_month - 9
    };
    let year = year_of_era + era * 400 + i64::from(month <= 2);
    format!("{year:04}-{month:02}-{date:02}")
}

pub fn shown_count(count: i64) -> Option<i64> {
    (count <= 0 || count >= INSIGHTS_SMALLEST).then_some(count.max(0))
}

pub fn shown_people(count: i64) -> Option<i64> {
    shown_count(count).map(|count| count / INSIGHTS_SMALLEST * INSIGHTS_SMALLEST)
}

pub fn shown_share(kept: i64, arrivals: i64) -> Option<i64> {
    (arrivals >= INSIGHTS_SMALLEST)
        .then(|| (kept.clamp(0, arrivals) * 200 + arrivals) / (arrivals * 2))
}

pub fn shown_hour(messages: i64) -> i64 {
    messages.max(0) / INSIGHTS_HOUR_STEP * INSIGHTS_HOUR_STEP
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct ReaderClock {
    first: i64,
    changes: Vec<(i64, i64)>,
}

fn offset(raw: &str) -> Option<i64> {
    raw.parse::<i64>()
        .ok()
        .filter(|minutes| (OFFSET_MIN..=OFFSET_MAX).contains(minutes) && minutes % OFFSET_STEP == 0)
}

impl ReaderClock {
    pub fn parse(raw: &str) -> Option<Self> {
        let raw = raw.trim();
        if raw.is_empty() {
            return Some(Self::default());
        }
        let mut parts = raw.split(',');
        let first = offset(parts.next()?)?;
        let mut changes: Vec<(i64, i64)> = Vec::new();
        for part in parts {
            let (at, minutes) = part.split_once(':')?;
            let at = at.parse::<i64>().ok()?;
            let apart = changes
                .last()
                .is_none_or(|(before, _)| at.saturating_sub(*before) >= OFFSET_CHANGES_APART);
            if !apart || changes.len() == OFFSET_CHANGES_MAX {
                return None;
            }
            changes.push((at, offset(minutes)?));
        }
        Some(Self { first, changes })
    }

    pub fn week_hour(&self, day: i64, hour: i64) -> usize {
        let middle = day * DAY_SECS + hour * HOUR_SECS + HOUR_SECS / 2;
        let minutes = self
            .changes
            .iter()
            .rev()
            .find(|(at, _)| *at <= middle)
            .map_or(self.first, |(_, minutes)| *minutes);
        let local = middle + minutes * 60;
        let weekday = (day_of(local) + 3).rem_euclid(7);
        let hour = local.rem_euclid(DAY_SECS) / HOUR_SECS;
        usize::try_from(weekday * 24 + hour).unwrap_or_default()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const MONDAY: i64 = 20_815;

    #[test]
    fn days_are_named_like_the_calendar() {
        assert_eq!(day_label(0), "1970-01-01");
        assert_eq!(day_label(11_016), "2000-02-29");
        assert_eq!(day_label(MONDAY), "2026-12-28");
        assert_eq!(day_label(MONDAY + 4), "2027-01-01");
        assert_eq!(day_of(-1), -1);
        assert_eq!(day_of(MONDAY * DAY_SECS + 5), MONDAY);
    }

    #[test]
    fn a_small_number_is_never_given() {
        assert_eq!(shown_count(0), Some(0));
        for few in 1..INSIGHTS_SMALLEST {
            assert_eq!(shown_count(few), None);
        }
        assert_eq!(shown_count(INSIGHTS_SMALLEST), Some(INSIGHTS_SMALLEST));
        assert_eq!(
            [0, 1, 4, 5, 9, 10, 14].map(shown_people),
            [Some(0), None, None, Some(5), Some(5), Some(10), Some(10)],
            "one more person does not show"
        );
        assert_eq!(shown_share(4, 4), None);
        assert_eq!(shown_share(4, 5), Some(80));
        assert_eq!(shown_share(9, 6), Some(100));
        assert_eq!(shown_share(1, 8), Some(13));
        assert_eq!(
            [0, 4, 5, 9, 10].map(shown_hour),
            [0, 0, 5, 5, 10],
            "an hour never tells one message from none"
        );
    }

    #[test]
    fn an_hour_lands_where_its_middle_falls_for_the_reader() {
        let utc = ReaderClock::parse("").expect("utc");
        assert_eq!(utc.week_hour(MONDAY, 0), 0);
        assert_eq!(utc.week_hour(MONDAY + 6, 23), 167);
        let paris = ReaderClock::parse("60").expect("paris");
        assert_eq!(paris.week_hour(MONDAY, 23), 24, "Tuesday, midnight");
        let new_york = ReaderClock::parse("-300").expect("new york");
        assert_eq!(new_york.week_hour(MONDAY, 2), 6 * 24 + 21, "Sunday, 21:00");
        let india = ReaderClock::parse("330").expect("india");
        assert_eq!(
            india.week_hour(MONDAY, 10),
            16,
            "15:30 to 16:30 is counted at 16:00"
        );
        let nepal = ReaderClock::parse("345").expect("nepal");
        assert_eq!(
            nepal.week_hour(MONDAY, 10),
            16,
            "15:45 to 16:45 is counted at 16:00"
        );
        assert_eq!(
            nepal.week_hour(MONDAY, 18),
            24,
            "23:45 to 00:45 is counted on Tuesday"
        );
        let newfoundland = ReaderClock::parse("-210").expect("newfoundland");
        assert_eq!(
            newfoundland.week_hour(MONDAY, 10),
            7,
            "06:30 to 07:30 is counted at 07:00"
        );
    }

    #[test]
    fn summer_time_changes_the_hour_from_its_own_day() {
        let change = 1_792_890_000;
        let paris = ReaderClock::parse(&format!("120,{change}:60")).expect("autumn");
        let before = day_of(change) - 7;
        let after = day_of(change) + 7;
        assert_eq!(paris.week_hour(before, 12) % 24, 14);
        assert_eq!(paris.week_hour(after, 12) % 24, 13);
        assert_eq!(
            paris.week_hour(before, 12) / 24,
            paris.week_hour(after, 12) / 24
        );
    }

    #[test]
    fn a_clock_that_isolates_an_hour_is_refused() {
        for wrong in [
            "x",
            "60,",
            "7",
            "900",
            "-735",
            "60,5",
            "60,5:x",
            "60,a:60",
            "60,1000:120,2000:60",
            "0,0:60,2000000:0,4000000:60,6000000:0,8000000:60",
        ] {
            assert_eq!(ReaderClock::parse(wrong), None, "{wrong}");
        }
        assert!(ReaderClock::parse("0,0:60,2000000:0,4000000:60,6000000:0").is_some());
    }

    #[test]
    fn ranges_and_requests_have_one_spelling() {
        for range in [
            InsightsRange::Week,
            InsightsRange::Month,
            InsightsRange::Quarter,
        ] {
            let raw = serde_json::to_value(range).expect("range");
            assert_eq!(raw, range.as_str());
            assert_eq!(range.as_str(), format!("{}d", range.days()));
        }
        assert!(serde_json::from_str::<InsightsRange>("\"365d\"").is_err());
        assert!(serde_json::from_str::<UpdateInsightsRequest>(
            r#"{"enabled":true,"keep_days":90}"#
        )
        .is_err());
        assert!(INSIGHTS_KEEP_DAYS.contains(&INSIGHTS_KEEP_DEFAULT_DAYS));
    }
}
