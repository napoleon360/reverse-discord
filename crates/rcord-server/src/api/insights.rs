use super::audit::Audit;
use super::guilds::{require_member, require_permission};
use super::moderation::{check_restriction, restriction};
use crate::auth::AuthUser;
use crate::error::{AppError, AppResult};
use crate::gateway::dispatcher::GatewayEvent;
use crate::state::AppState;
use axum::extract::{Path, Query, State};
use axum::http::header::{CACHE_CONTROL, CONTENT_DISPOSITION, CONTENT_TYPE};
use axum::response::{IntoResponse, Response};
use axum::routing::get;
use axum::{Json, Router};
use rcord_db::repos::insights::{self, Cohort, InviteRow, Report};
use rcord_db::repos::{channels, guilds, roles};
use rcord_proto::ids::{ChannelId, GuildId, UserId};
use rcord_proto::insights::{
    day_label, day_of, shown_count, shown_hour, shown_people, shown_share, GuildInsights,
    GuildInsightsEvent, InsightsChannel, InsightsDay, InsightsInvite, InsightsNotice,
    InsightsOthers, InsightsQuery, InsightsRetention, InsightsSettings, ReaderClock,
    UpdateInsightsRequest, GUILD_INSIGHTS_UPDATE, INSIGHTS_HOUR_STEP, INSIGHTS_KEEP_DAYS,
    INSIGHTS_SMALLEST, WEEK_HOURS,
};
use rcord_proto::moderation::AuditActionType;
use rcord_proto::rest::Channel;
use rcord_proto::Permissions;
use std::cmp::Reverse;
use std::collections::{BTreeSet, HashMap};
use std::time::Duration;

const MINUTE: Duration = Duration::from_secs(60);
const READ_LIMIT: u32 = 60;
const EXPORT_LIMIT: u32 = 10;
const CHANGE_LIMIT: u32 = 20;
const BAD_CLOCK: &str = "offsets must be a time zone offset in minutes, then its later changes";
const BAD_KEEP: &str = "keep_days must be 30, 90, 180 or 365";
const WEEKDAYS: [&str; 7] = [
    "lundi", "mardi", "mercredi", "jeudi", "vendredi", "samedi", "dimanche",
];
const HEADINGS: [&str; 12] = [
    "Type",
    "Jour (UTC)",
    "Nom",
    "Membres",
    "Arrivées",
    "Départs",
    "Messages",
    "Auteurs actifs",
    "Minutes vocales",
    "Utilisateurs vocaux",
    "Encore là après 1 jour (%)",
    "Encore là après 7 jours (%)",
];

pub fn routes() -> Router<AppState> {
    Router::new()
        .route("/guilds/{guild_id}/insights", get(show).put(update))
        .route("/guilds/{guild_id}/insights/notice", get(notice))
        .route("/guilds/{guild_id}/insights/export.csv", get(export))
}

fn now() -> i64 {
    i64::try_from(AppState::now_secs()).unwrap_or(i64::MAX)
}

async fn require_reader(state: &AppState, guild_id: GuildId, user_id: UserId) -> AppResult<bool> {
    require_member(state, guild_id, user_id).await?;
    let granted = guilds::member_permissions(&state.db.pool, guild_id, user_id).await?;
    let manages = granted.grants(Permissions::MANAGE_GUILD);
    if !manages && !granted.grants(Permissions::VIEW_AUDIT_LOG) {
        return Err(AppError::Forbidden);
    }
    let restriction = restriction(state, guild_id, user_id, granted).await?;
    check_restriction(restriction, Permissions::VIEW_AUDIT_LOG)?;
    Ok(manages)
}

fn share(cohort: Cohort) -> Option<i64> {
    shown_share(cohort.kept, cohort.arrivals)
}

fn invites_for(manages: bool, mut rows: Vec<InviteRow>) -> Vec<InsightsInvite> {
    rows.sort_by(|left, right| {
        let place = |row: &InviteRow| (Reverse(shown_count(row.arrivals)), !row.vanity);
        place(left)
            .cmp(&place(right))
            .then_with(|| left.code.cmp(&right.code))
    });
    rows.into_iter()
        .map(|row| InsightsInvite {
            vanity: row.vanity,
            code: manages.then_some(row.code),
            arrivals: shown_count(row.arrivals),
            kept_week_percent: share(row.week),
        })
        .collect()
}

fn rooms_for(
    report: &Report,
    read: &BTreeSet<ChannelId>,
    listed: Vec<Channel>,
) -> (Vec<InsightsChannel>, InsightsOthers) {
    let names: HashMap<ChannelId, Channel> = listed
        .into_iter()
        .filter(|channel| !channel.is_temporary())
        .map(|channel| (channel.id, channel))
        .collect();
    let mut others = report.days.iter().fold((0, 0), |sum, day| {
        (sum.0 + day.messages, sum.1 + day.voice_secs)
    });
    let mut shown: Vec<InsightsChannel> = report
        .rooms
        .iter()
        .filter(|room| !room.count.is_empty() && read.contains(&room.channel_id))
        .filter_map(|room| {
            let channel = names.get(&room.channel_id)?;
            others.0 -= room.count.messages;
            others.1 -= room.count.voice_secs;
            Some(InsightsChannel {
                channel_id: channel.id,
                name: channel.name.clone(),
                kind: channel.kind,
                messages: room.count.messages,
                voice_minutes: room.count.voice_secs / 60,
            })
        })
        .collect();
    shown.sort_by_key(|room| {
        (
            Reverse(room.messages),
            Reverse(room.voice_minutes),
            room.channel_id,
        )
    });
    let others = InsightsOthers {
        messages: others.0.max(0),
        voice_minutes: others.1.max(0) / 60,
    };
    (shown, others)
}

async fn view(
    state: &AppState,
    guild_id: GuildId,
    user_id: UserId,
    query: &InsightsQuery,
) -> AppResult<GuildInsights> {
    let manages = require_reader(state, guild_id, user_id).await?;
    let clock =
        ReaderClock::parse(&query.offsets).ok_or_else(|| AppError::BadRequest(BAD_CLOCK.into()))?;
    let pool = &state.db.pool;
    let to = day_of(now());
    let from = to - query.range.days() + 1;
    let settings = insights::settings(pool, guild_id).await?;
    let report = insights::report(pool, guild_id, from, to).await?;
    let listed = channels::list_guild(pool, guild_id).await?;
    let read: BTreeSet<ChannelId> = roles::visible_channel_ids(pool, guild_id, user_id)
        .await?
        .ok_or(AppError::NotFound)?
        .into_iter()
        .collect();
    let (rooms, others) = rooms_for(&report, &read, listed);
    let mut hours = vec![0; WEEK_HOURS];
    for (day, hour, messages) in &report.hours {
        if let Some(cell) = hours.get_mut(clock.week_hour(*day, *hour)) {
            *cell += messages;
        }
    }
    Ok(GuildInsights {
        settings,
        manages,
        range: query.range,
        from: day_label(from),
        to: day_label(to),
        smallest: INSIGHTS_SMALLEST,
        hour_step: INSIGHTS_HOUR_STEP,
        counted_at: state.insights.counted_at(),
        members: report.members,
        days: report
            .days
            .iter()
            .map(|day| InsightsDay {
                day: day_label(day.day),
                members: day.members,
                arrivals: day.arrivals,
                departures: day.departures,
                messages: day.messages,
                active_authors: shown_people(day.active_authors),
                voice_minutes: day.voice_secs / 60,
                voice_users: shown_people(day.voice_users),
            })
            .collect(),
        retention: InsightsRetention {
            first_day_percent: share(report.first_day),
            week_percent: share(report.week),
        },
        channels: rooms,
        others,
        invites: invites_for(manages, report.invites),
        hours: hours.into_iter().map(shown_hour).collect(),
    })
}

pub async fn show(
    State(state): State<AppState>,
    user: AuthUser,
    Path(guild_id): Path<u64>,
    Query(query): Query<InsightsQuery>,
) -> AppResult<Json<GuildInsights>> {
    state.throttle(&format!("insights:{}", user.id), READ_LIMIT, MINUTE)?;
    let guild_id = GuildId::from_u64(guild_id);
    Ok(Json(view(&state, guild_id, user.id, &query).await?))
}

pub async fn notice(
    State(state): State<AppState>,
    user: AuthUser,
    Path(guild_id): Path<u64>,
) -> AppResult<Json<InsightsNotice>> {
    state.throttle(&format!("insights-notice:{}", user.id), READ_LIMIT, MINUTE)?;
    let guild_id = GuildId::from_u64(guild_id);
    require_member(&state, guild_id, user.id).await?;
    Ok(Json(
        insights::settings(&state.db.pool, guild_id).await?.into(),
    ))
}

fn unseen(letter: char) -> bool {
    letter.is_whitespace()
        || letter.is_control()
        || matches!(
            letter,
            '"' | '\u{ad}'
                | '\u{200b}'..='\u{200f}'
                | '\u{202a}'..='\u{202e}'
                | '\u{2060}'..='\u{2069}'
                | '\u{feff}'
        )
}

fn may_call(text: &str) -> bool {
    text.contains([
        '(', '[', '|', '!', '=', '@', '（', '［', '｜', '！', '＝', '＠',
    ])
}

fn starts_a_formula(text: &str, from: usize, part: &str) -> bool {
    let part = part.trim_start_matches(unseen);
    part.starts_with(['=', '@', '＝', '＠'])
        || (part.starts_with(['+', '-', '＋', '－']) && (from == 0 || may_call(&text[from..])))
}

fn cell(text: &str) -> String {
    let mut safe = String::with_capacity(text.len() + 2);
    if text.starts_with(['\t', '\r', '\n']) {
        safe.push('\'');
    }
    let mut from = 0;
    for part in text.split_inclusive([',', ';', '\t', '\r', '\n']) {
        if starts_a_formula(text, from, part) {
            safe.push('\'');
        }
        safe.push_str(part);
        from += part.len();
    }
    format!("\"{}\"", safe.replace('"', "\"\""))
}

fn few(count: Option<i64>) -> String {
    count.map_or_else(
        || cell(&format!("moins de {INSIGHTS_SMALLEST}")),
        |count| count.to_string(),
    )
}

fn people(count: Option<i64>) -> String {
    match count {
        Some(count) if count > 0 => cell(&format!("{count} ou plus")),
        count => few(count),
    }
}

fn percent(share: Option<i64>) -> String {
    share.map_or_else(
        || cell(&format!("moins de {INSIGHTS_SMALLEST} arrivées mesurées")),
        |share| share.to_string(),
    )
}

fn row(cells: &[(usize, String)]) -> String {
    let mut line = vec![String::new(); HEADINGS.len()];
    for (place, value) in cells {
        line[*place].clone_from(value);
    }
    line.join(";") + "\r\n"
}

fn sheet(insights: &GuildInsights) -> String {
    let mut text = String::from("\u{feff}");
    text.push_str(&HEADINGS.map(cell).join(";"));
    text.push_str("\r\n");
    for day in &insights.days {
        text.push_str(&row(&[
            (0, cell("Jour")),
            (1, cell(&day.day)),
            (3, day.members.to_string()),
            (4, day.arrivals.to_string()),
            (5, day.departures.to_string()),
            (6, day.messages.to_string()),
            (7, people(day.active_authors)),
            (8, day.voice_minutes.to_string()),
            (9, people(day.voice_users)),
        ]));
    }
    text.push_str(&row(&[
        (0, cell("Rétention")),
        (2, cell(&format!("Du {} au {}", insights.from, insights.to))),
        (10, percent(insights.retention.first_day_percent)),
        (11, percent(insights.retention.week_percent)),
    ]));
    for room in &insights.channels {
        text.push_str(&row(&[
            (0, cell("Salon")),
            (2, cell(&room.name)),
            (6, room.messages.to_string()),
            (8, room.voice_minutes.to_string()),
        ]));
    }
    text.push_str(&row(&[
        (0, cell("Autres salons")),
        (6, insights.others.messages.to_string()),
        (8, insights.others.voice_minutes.to_string()),
    ]));
    let mut unnamed = 0;
    for invite in &insights.invites {
        let name = match (&invite.code, invite.vanity) {
            (Some(code), _) => code.clone(),
            (None, true) => "Adresse personnalisée".into(),
            (None, false) => {
                unnamed += 1;
                format!("Invitation {unnamed}")
            }
        };
        text.push_str(&row(&[
            (0, cell("Invitation")),
            (2, cell(&name)),
            (4, few(invite.arrivals)),
            (11, percent(invite.kept_week_percent)),
        ]));
    }
    for (place, messages) in insights.hours.iter().enumerate() {
        let shown = if *messages == 0 {
            format!("moins de {INSIGHTS_HOUR_STEP}")
        } else {
            format!("{messages} à {}", messages + INSIGHTS_HOUR_STEP - 1)
        };
        text.push_str(&row(&[
            (0, cell("Heure")),
            (
                2,
                cell(&format!("{} {} h", WEEKDAYS[place / 24 % 7], place % 24)),
            ),
            (6, cell(&shown)),
        ]));
    }
    text
}

pub async fn export(
    State(state): State<AppState>,
    user: AuthUser,
    Path(guild_id): Path<u64>,
    Query(query): Query<InsightsQuery>,
) -> AppResult<Response> {
    state.throttle(
        &format!("insights-export:{}", user.id),
        EXPORT_LIMIT,
        MINUTE,
    )?;
    let guild_id = GuildId::from_u64(guild_id);
    let insights = view(&state, guild_id, user.id, &query).await?;
    let name = format!(
        "attachment; filename=\"rcord-statistiques-{guild_id}-{}.csv\"",
        query.range.as_str()
    );
    Ok((
        [
            (CONTENT_TYPE, "text/csv; charset=utf-8"),
            (CONTENT_DISPOSITION, name.as_str()),
            (CACHE_CONTROL, "no-store"),
        ],
        sheet(&insights),
    )
        .into_response())
}

async fn tell_readers(state: &AppState, guild_id: GuildId) -> AppResult<()> {
    let pool = &state.db.pool;
    let mut readers: BTreeSet<UserId> = BTreeSet::new();
    for permission in [Permissions::MANAGE_GUILD, Permissions::VIEW_AUDIT_LOG] {
        readers.extend(guilds::members_with(pool, guild_id, permission).await?);
    }
    let readers: Vec<UserId> = readers.into_iter().collect();
    let payload = GatewayEvent::payload(&GuildInsightsEvent { guild_id });
    for event in GatewayEvent::users(&readers, GUILD_INSIGHTS_UPDATE, &payload) {
        let _ = state.events.send(event);
    }
    Ok(())
}

pub async fn update(
    State(state): State<AppState>,
    user: AuthUser,
    Path(guild_id): Path<u64>,
    Json(body): Json<UpdateInsightsRequest>,
) -> AppResult<Json<InsightsSettings>> {
    let guild_id = GuildId::from_u64(guild_id);
    require_permission(&state, guild_id, user.id, Permissions::MANAGE_GUILD).await?;
    state.throttle(
        &format!("insights-change:{}", user.id),
        CHANGE_LIMIT,
        MINUTE,
    )?;
    if !INSIGHTS_KEEP_DAYS.contains(&body.keep_days) {
        return Err(AppError::BadRequest(BAD_KEEP.into()));
    }
    let saved = insights::save(&state.db.pool, guild_id, &body, now())
        .await?
        .ok_or_else(super::guide::settings_changed)?;
    let (before, after) = (saved.before, saved.after);
    state.insights.follow(&after);
    if (before.enabled, before.keep_days) != (after.enabled, after.keep_days) {
        Audit::new(guild_id, user.id, AuditActionType::InsightsUpdate)
            .changes(serde_json::json!({
                "enabled": { "old": before.enabled, "new": after.enabled },
                "keep_days": { "old": before.keep_days, "new": after.keep_days },
            }))
            .record(&state)
            .await;
        if let Err(error) = tell_readers(&state, guild_id).await {
            tracing::warn!(%error, %guild_id, "readers could not be told about the statistics settings");
        }
    }
    Ok(Json(after))
}

#[cfg(test)]
mod tests {
    use super::*;
    use rcord_db::repos::insights::{DayRow, RoomCount, RoomRow};
    use rcord_proto::rest::ChannelType;

    fn invite(vanity: bool, code: &str, arrivals: i64) -> InviteRow {
        InviteRow {
            vanity,
            code: code.into(),
            arrivals,
            week: Cohort::default(),
        }
    }

    #[test]
    fn small_invitations_are_neither_counted_nor_ranked() {
        let rows = vec![
            invite(false, "zebre", 4),
            invite(false, "abri", 1),
            invite(false, "grand", 12),
            invite(true, "atelier", 5),
        ];
        let shown = invites_for(true, rows.clone());
        let read: Vec<(Option<&str>, Option<i64>)> = shown
            .iter()
            .map(|entry| (entry.code.as_deref(), entry.arrivals))
            .collect();
        assert_eq!(
            read,
            [
                (Some("grand"), Some(12)),
                (Some("atelier"), Some(5)),
                (Some("abri"), None),
                (Some("zebre"), None),
            ]
        );
        assert!(invites_for(false, rows)
            .iter()
            .all(|entry| entry.code.is_none()));
    }

    #[test]
    fn a_room_out_of_sight_only_adds_to_the_others() {
        let count = |messages, voice_secs| RoomCount {
            messages,
            voice_secs,
        };
        let report = Report {
            days: vec![DayRow {
                messages: 30,
                voice_secs: 600,
                ..DayRow::default()
            }],
            rooms: vec![
                RoomRow {
                    channel_id: ChannelId::from_u64(1),
                    count: count(12, 0),
                },
                RoomRow {
                    channel_id: ChannelId::from_u64(2),
                    count: count(8, 540),
                },
            ],
            ..Report::default()
        };
        let listed: Vec<Channel> = [1, 2]
            .map(|id| Channel {
                id: ChannelId::from_u64(id),
                guild_id: GuildId::from_u64(10),
                name: format!("salon-{id}"),
                kind: ChannelType::Text,
                parent_id: None,
                position: 0,
                topic: String::new(),
                slowmode_secs: 0,
                user_limit: 0,
                voice_status: String::new(),
                is_temp_voice_generator: false,
                temp_voice_owner_id: None,
                is_announcement: false,
                default_spoiler: false,
                summaries_disabled: false,
                permission_overwrites: Vec::new(),
                voice_encrypted: false,
                nsfw: false,
                public_web: false,
                adult_summaries: false,
            })
            .into();
        let read = BTreeSet::from([ChannelId::from_u64(1)]);
        let (shown, others) = rooms_for(&report, &read, listed);
        assert_eq!(shown.len(), 1);
        assert_eq!((others.messages, others.voice_minutes), (18, 10));
        assert!(!serde_json::to_string(&shown)
            .expect("json")
            .contains("salon-2"));
    }

    #[test]
    fn a_cell_never_becomes_a_formula() {
        for start in ["=", "+", "-", "@", "\t", "\r"] {
            assert_eq!(cell(&format!("{start}1+1")), format!("\"'{start}1+1\""));
        }
        for hidden in [
            " ", "\u{a0}", "\u{200b}", "\u{202e}", "\u{feff}", "\u{0}", "\"",
        ] {
            assert!(
                cell(&format!("{hidden}=1+1")).starts_with("\"'"),
                "{hidden:?}"
            );
        }
        for separator in [",", ";", "\t", "\n"] {
            assert_eq!(
                cell(&format!("a{separator} @b")),
                format!("\"a{separator}' @b\""),
                "a sheet split on another sign starts no formula either"
            );
        }
        for harmless in [
            "salon-1 + 2 = 3",
            "général, -18",
            "a - b",
            "Lecture, écoute, + de 18 ans",
            "a; - b",
        ] {
            assert_eq!(cell(harmless), format!("\"{harmless}\""));
        }
        for (hostile, safe) in [
            ("a,-1+f(2)", "a,'-1+f(2)"),
            ("a,+{1;2}*cmd|' /C x'!A0", "a,'+{1;2}*cmd|' /C x'!A0"),
            ("a; -[b]c", "a;' -[b]c"),
            ("a,=b", "a,'=b"),
            ("a, \n=b", "a, \n'=b"),
        ] {
            assert_eq!(cell(hostile), format!("\"{safe}\""));
        }
        assert_eq!(cell("a;\"b\"\nc"), "\"a;\"\"b\"\"\nc\"");
        assert_eq!(few(None), "\"moins de 5\"");
        assert_eq!(few(Some(12)), "12");
        assert_eq!(people(None), "\"moins de 5\"");
        assert_eq!(people(Some(0)), "0");
        assert_eq!(people(Some(10)), "\"10 ou plus\"");
    }
}
