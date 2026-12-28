use super::begin_immediate;
use rcord_proto::full_profile::{
    known_decoration, known_effect, known_nameplate, ranked_badges, ProfileBadge, ProfileDetails,
    ProfileTheme, RecentActivity, LONG_TIME_MEMBER_SECS, PIONEER_WINDOW_SECS,
    RECENT_ACTIVITIES_MAX,
};
use rcord_proto::identity::{
    arranged_badges, arranged_ranked, stored_badge_layout, BadgeLayout, DisplayNameStyle,
};
use rcord_proto::ids::{GuildId, Snowflake, UserId};
use rcord_proto::presence::ActivityKind;
use sqlx::{Sqlite, SqlitePool, Transaction};

pub const ACTIVITY_MERGE_SECS: i64 = 60;

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ProfileBasics {
    pub pronouns: Option<String>,
    pub theme: Option<ProfileTheme>,
    pub avatar_decoration: Option<String>,
    pub profile_effect: Option<String>,
    pub nameplate: Option<String>,
    pub created_at: i64,
    pub bot: bool,
    pub system: bool,
    pub official: bool,
    pub instance_admin: bool,
    pub founder: bool,
    pub pioneer: bool,
    pub hide_activity: bool,
    pub badge_layout: BadgeLayout,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ActivityAudience {
    Everything,
    SharedInGuilds,
    Nothing,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct DetailsView {
    pub activities: ActivityAudience,
    pub guild: Option<GuildId>,
    pub now: i64,
    pub own: bool,
    pub moderator: bool,
    pub supporter: bool,
}

#[derive(Clone, Copy, Debug, Default)]
pub struct DetailsChanges<'a> {
    pub pronouns: Option<Option<&'a str>>,
    pub theme: Option<Option<ProfileTheme>>,
    pub avatar_decoration: Option<Option<&'a str>>,
    pub profile_effect: Option<Option<&'a str>>,
    pub nameplate: Option<Option<&'a str>>,
    pub showcase_games: Option<&'a [String]>,
    pub hide_activity_badges: Option<bool>,
    pub profile_frame: Option<Option<&'a str>>,
    pub name_style: Option<Option<DisplayNameStyle>>,
    pub custom_decoration: Option<Option<Snowflake>>,
    pub badge_layout: Option<&'a BadgeLayout>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ActivitySpan {
    pub kind: ActivityKind,
    pub name: String,
    pub details: Option<String>,
    pub started_at: i64,
    pub ended_at: i64,
    pub in_guilds: bool,
}

type BasicsRow = (
    Option<String>,
    Option<i64>,
    Option<i64>,
    Option<String>,
    Option<String>,
    Option<String>,
    i64,
    i64,
    i64,
    i64,
    i64,
    Option<i64>,
    Option<i64>,
    Option<String>,
);

const fn kind_name(kind: ActivityKind) -> Option<&'static str> {
    match kind {
        ActivityKind::Playing => Some("playing"),
        ActivityKind::Listening => Some("listening"),
        ActivityKind::Watching => Some("watching"),
        ActivityKind::Streaming => Some("streaming"),
        ActivityKind::Custom => None,
    }
}

fn kind_of(raw: &str) -> Option<ActivityKind> {
    match raw {
        "playing" => Some(ActivityKind::Playing),
        "listening" => Some(ActivityKind::Listening),
        "watching" => Some(ActivityKind::Watching),
        "streaming" => Some(ActivityKind::Streaming),
        _ => None,
    }
}

pub async fn basics(pool: &SqlitePool, user_id: UserId) -> sqlx::Result<Option<ProfileBasics>> {
    let row = sqlx::query_as::<_, BasicsRow>(
        "WITH first AS (
             SELECT id, COALESCE(CAST(strftime('%s', created_at) AS INTEGER), 0) AS at
             FROM users WHERE is_bot = 0 AND is_system = 0
             ORDER BY created_at, id LIMIT 1
         )
         SELECT pronouns, theme_primary, theme_accent, avatar_decoration, profile_effect, nameplate,
                COALESCE(CAST(strftime('%s', created_at) AS INTEGER), 0), is_bot + 2 * is_official, is_system,
                is_instance_admin, hide_activity_badges,
                (SELECT id FROM first), (SELECT at FROM first), badge_layout_json
         FROM users WHERE id = ?",
    )
    .bind(user_id.as_u64() as i64)
    .fetch_optional(pool)
    .await?;
    Ok(row.map(
        |(
            pronouns,
            primary,
            accent,
            avatar_decoration,
            profile_effect,
            nameplate,
            created_at,
            bot,
            system,
            admin,
            hide,
            first_id,
            first_at,
            layout,
        )| {
            let human = bot == 0 && system == 0;
            let founder = human && first_id == Some(user_id.as_u64() as i64);
            let pioneer = human
                && !founder
                && created_at > 0
                && first_at.is_some_and(|first| {
                    first > 0 && created_at.saturating_sub(first) <= PIONEER_WINDOW_SECS
                });
            ProfileBasics {
                pronouns,
                theme: super::users::stored_theme(primary, accent),
                avatar_decoration: known_decoration(avatar_decoration),
                profile_effect: known_effect(profile_effect),
                nameplate: known_nameplate(nameplate),
                created_at,
                bot: bot != 0,
                system: system != 0,
                official: bot >= 2,
                instance_admin: human && admin != 0,
                founder,
                pioneer,
                hide_activity: hide != 0,
                badge_layout: stored_badge_layout(layout.as_deref()),
            }
        },
    ))
}

pub fn badges(
    basics: &ProfileBasics,
    develops: bool,
    moderator: bool,
    supporter: bool,
    now: i64,
) -> Vec<ProfileBadge> {
    let mut badges = Vec::new();
    if basics.system {
        badges.push(ProfileBadge::System);
    }
    if basics.official {
        badges.push(ProfileBadge::Official);
    }
    if basics.bot {
        badges.push(ProfileBadge::Bot);
    }
    if basics.founder {
        badges.push(ProfileBadge::Founder);
    }
    if basics.instance_admin {
        badges.push(ProfileBadge::InstanceAdmin);
    }
    if moderator && !basics.bot && !basics.system {
        badges.push(ProfileBadge::GuildModerator);
    }
    if supporter && !basics.bot && !basics.system {
        badges.push(ProfileBadge::GuildSupporter);
    }
    if develops {
        badges.push(ProfileBadge::ActiveDeveloper);
    }
    if basics.pioneer {
        badges.push(ProfileBadge::Pioneer);
    }
    if !basics.system
        && !basics.bot
        && basics.created_at > 0
        && now.saturating_sub(basics.created_at) >= LONG_TIME_MEMBER_SECS
    {
        badges.push(ProfileBadge::LongTimeMember);
    }
    badges
}

pub async fn develops(pool: &SqlitePool, user_id: UserId) -> sqlx::Result<bool> {
    let (owned,) = sqlx::query_as::<_, (i64,)>(
        "SELECT EXISTS (SELECT 1 FROM applications WHERE owner_id = ?)",
    )
    .bind(user_id.as_u64() as i64)
    .fetch_one(pool)
    .await?;
    Ok(owned != 0)
}

pub async fn joined_at(
    pool: &SqlitePool,
    guild_id: GuildId,
    user_id: UserId,
) -> sqlx::Result<Option<i64>> {
    let row = sqlx::query_as::<_, (Option<i64>,)>(
        "SELECT CAST(strftime('%s', joined_at) AS INTEGER) FROM guild_members
         WHERE guild_id = ? AND user_id = ?",
    )
    .bind(guild_id.as_u64() as i64)
    .bind(user_id.as_u64() as i64)
    .fetch_optional(pool)
    .await?;
    Ok(row.and_then(|(at,)| at))
}

pub async fn showcase_games(pool: &SqlitePool, user_id: UserId) -> sqlx::Result<Vec<String>> {
    let rows = sqlx::query_as::<_, (String,)>(
        "SELECT name FROM user_showcase_games WHERE user_id = ? ORDER BY position",
    )
    .bind(user_id.as_u64() as i64)
    .fetch_all(pool)
    .await?;
    Ok(rows.into_iter().map(|(name,)| name).collect())
}

async fn replace_games(
    tx: &mut Transaction<'static, Sqlite>,
    user_id: UserId,
    games: &[String],
) -> sqlx::Result<()> {
    sqlx::query("DELETE FROM user_showcase_games WHERE user_id = ?")
        .bind(user_id.as_u64() as i64)
        .execute(&mut **tx)
        .await?;
    for (position, name) in games.iter().enumerate() {
        sqlx::query("INSERT INTO user_showcase_games (user_id, position, name) VALUES (?, ?, ?)")
            .bind(user_id.as_u64() as i64)
            .bind(position as i64)
            .bind(name)
            .execute(&mut **tx)
            .await?;
    }
    Ok(())
}

pub async fn update(
    pool: &SqlitePool,
    user_id: UserId,
    changes: DetailsChanges<'_>,
) -> sqlx::Result<bool> {
    let mut tx = begin_immediate(pool).await?;
    let theme = changes.theme.flatten();
    let name_style = changes.name_style.flatten();
    let updated = sqlx::query(
        "UPDATE users SET
             pronouns = CASE WHEN ?1 THEN ?2 ELSE pronouns END,
             theme_primary = CASE WHEN ?3 THEN ?4 ELSE theme_primary END,
             theme_accent = CASE WHEN ?3 THEN ?5 ELSE theme_accent END,
             avatar_decoration = CASE WHEN ?6 THEN ?7 ELSE avatar_decoration END,
             hide_activity_badges = CASE WHEN ?9 THEN ?10 ELSE hide_activity_badges END,
             profile_effect = CASE WHEN ?11 THEN ?12 ELSE profile_effect END,
             nameplate = CASE WHEN ?13 THEN ?14 ELSE nameplate END,
             profile_frame = CASE WHEN ?15 THEN ?16 ELSE profile_frame END,
             name_font = CASE WHEN ?17 THEN ?18 ELSE name_font END,
             name_color = CASE WHEN ?17 THEN ?19 ELSE name_color END,
             name_gradient = CASE WHEN ?17 THEN ?20 ELSE name_gradient END,
             custom_decoration_id = CASE WHEN ?21 THEN ?22 ELSE custom_decoration_id END,
             badge_layout_json = CASE WHEN ?23 THEN ?24 ELSE badge_layout_json END
         WHERE id = ?8 AND deleted_at IS NULL",
    )
    .bind(changes.pronouns.is_some())
    .bind(changes.pronouns.flatten())
    .bind(changes.theme.is_some())
    .bind(theme.map(|theme| i64::from(theme.primary)))
    .bind(theme.map(|theme| i64::from(theme.accent)))
    .bind(changes.avatar_decoration.is_some())
    .bind(changes.avatar_decoration.flatten())
    .bind(user_id.as_u64() as i64)
    .bind(changes.hide_activity_badges.is_some())
    .bind(i64::from(changes.hide_activity_badges.unwrap_or(false)))
    .bind(changes.profile_effect.is_some())
    .bind(changes.profile_effect.flatten())
    .bind(changes.nameplate.is_some())
    .bind(changes.nameplate.flatten())
    .bind(changes.profile_frame.is_some())
    .bind(changes.profile_frame.flatten())
    .bind(changes.name_style.is_some())
    .bind(name_style.map(|style| style.font.as_str()))
    .bind(name_style.and_then(|style| style.color).map(i64::from))
    .bind(name_style.and_then(|style| style.gradient).map(i64::from))
    .bind(changes.custom_decoration.is_some())
    .bind(
        changes
            .custom_decoration
            .flatten()
            .map(|id| id.as_u64() as i64),
    )
    .bind(changes.badge_layout.is_some())
    .bind(
        changes
            .badge_layout
            .filter(|layout| !layout.is_empty())
            .and_then(|layout| serde_json::to_string(layout).ok()),
    )
    .execute(&mut *tx)
    .await?
    .rows_affected();
    if updated == 0 {
        return Ok(false);
    }
    if let Some(games) = changes.showcase_games {
        replace_games(&mut tx, user_id, games).await?;
    }
    tx.commit().await?;
    Ok(true)
}

pub async fn record_activities(
    pool: &SqlitePool,
    user_id: UserId,
    spans: &[ActivitySpan],
) -> sqlx::Result<usize> {
    let kept: Vec<(&ActivitySpan, &'static str)> = spans
        .iter()
        .filter_map(|span| kind_name(span.kind).map(|kind| (span, kind)))
        .filter(|(span, _)| !span.name.trim().is_empty() && span.ended_at >= span.started_at)
        .collect();
    if kept.is_empty() {
        return Ok(0);
    }
    let user = user_id.as_u64() as i64;
    let mut tx = begin_immediate(pool).await?;
    for (span, kind) in &kept {
        let name: String = span.name.chars().take(128).collect();
        let merged = sqlx::query(
            "UPDATE user_activity_history SET
                 started_at = MIN(started_at, ?1),
                 ended_at = MAX(ended_at, ?2),
                 details = COALESCE(?3, details),
                 in_guilds = ?4
             WHERE id = (SELECT id FROM user_activity_history
                         WHERE user_id = ?5 AND kind = ?6 AND lower(name) = lower(?7)
                         ORDER BY ended_at DESC, id DESC LIMIT 1)
               AND ended_at + ?8 >= ?1",
        )
        .bind(span.started_at)
        .bind(span.ended_at)
        .bind(&span.details)
        .bind(span.in_guilds)
        .bind(user)
        .bind(*kind)
        .bind(&name)
        .bind(ACTIVITY_MERGE_SECS)
        .execute(&mut *tx)
        .await?
        .rows_affected();
        if merged > 0 {
            continue;
        }
        sqlx::query(
            "INSERT INTO user_activity_history
                 (user_id, kind, name, details, started_at, ended_at, in_guilds)
             VALUES (?, ?, ?, ?, ?, ?, ?)",
        )
        .bind(user)
        .bind(*kind)
        .bind(&name)
        .bind(&span.details)
        .bind(span.started_at)
        .bind(span.ended_at)
        .bind(span.in_guilds)
        .execute(&mut *tx)
        .await?;
    }
    sqlx::query(
        "DELETE FROM user_activity_history
         WHERE user_id = ?1 AND id NOT IN (
             SELECT id FROM user_activity_history WHERE user_id = ?1
             ORDER BY ended_at DESC, id DESC LIMIT ?2)",
    )
    .bind(user)
    .bind(RECENT_ACTIVITIES_MAX as i64)
    .execute(&mut *tx)
    .await?;
    tx.commit().await?;
    Ok(kept.len())
}

pub async fn recent_activities(
    pool: &SqlitePool,
    user_id: UserId,
    audience: ActivityAudience,
) -> sqlx::Result<Vec<RecentActivity>> {
    if audience == ActivityAudience::Nothing {
        return Ok(Vec::new());
    }
    let rows = sqlx::query_as::<_, (String, String, Option<String>, i64, i64)>(
        "SELECT kind, name, details, started_at, ended_at FROM user_activity_history
         WHERE user_id = ? AND (? OR in_guilds = 1)
         ORDER BY ended_at DESC, id DESC LIMIT ?",
    )
    .bind(user_id.as_u64() as i64)
    .bind(audience == ActivityAudience::Everything)
    .bind(RECENT_ACTIVITIES_MAX as i64)
    .fetch_all(pool)
    .await?;
    Ok(rows
        .into_iter()
        .filter_map(|(kind, name, details, started_at, ended_at)| {
            kind_of(&kind).map(|kind| RecentActivity {
                kind,
                name,
                details,
                started_at,
                ended_at,
            })
        })
        .collect())
}

pub async fn details(
    pool: &SqlitePool,
    user_id: UserId,
    view: DetailsView,
) -> sqlx::Result<Option<ProfileDetails>> {
    let Some(basics) = basics(pool, user_id).await? else {
        return Ok(None);
    };
    let develops = develops(pool, user_id).await?;
    let guild_joined_at = match view.guild {
        Some(guild) => joined_at(pool, guild, user_id).await?,
        None => None,
    };
    let human = !basics.bot && !basics.system;
    let mut ranked = if human {
        let age = if basics.created_at > 0 {
            view.now.saturating_sub(basics.created_at)
        } else {
            0
        };
        ranked_badges(age, super::activity_time::totals(pool, user_id).await?)
    } else {
        Vec::new()
    };
    if basics.hide_activity && !view.own {
        ranked.retain(|badge| !badge.kind.is_activity());
    }
    arranged_ranked(&mut ranked, &basics.badge_layout, view.own);
    let mut shown = badges(&basics, develops, view.moderator, view.supporter, view.now);
    arranged_badges(&mut shown, &basics.badge_layout, view.own);
    let cosmetics = super::users::cosmetics_of(pool, user_id).await?;
    let entrance_sound = if view.own {
        super::entrance::describe(pool, user_id, super::entrance::Scope::Global).await?
    } else {
        None
    };
    Ok(Some(ProfileDetails {
        badges: shown,
        ranked_badges: ranked,
        profile_frame: cosmetics.profile_frame,
        display_name_style: cosmetics.display_name_style,
        custom_decoration: cosmetics.custom_decoration,
        tag: cosmetics.tag,
        badge_layout: view.own.then(|| basics.badge_layout.clone()),
        entrance_sound,
        hide_activity_badges: (view.own && human).then_some(basics.hide_activity),
        pronouns: basics.pronouns,
        theme: basics.theme,
        avatar_decoration: basics.avatar_decoration,
        profile_effect: basics.profile_effect,
        nameplate: basics.nameplate,
        showcase_games: showcase_games(pool, user_id).await?,
        connections: super::connections::public(pool, user_id).await?,
        created_at: basics.created_at,
        guild_joined_at,
        recent_activities: recent_activities(pool, user_id, view.activities).await?,
        friend_nickname: None,
    }))
}

pub(crate) async fn erase(
    tx: &mut Transaction<'static, Sqlite>,
    user_id: UserId,
) -> sqlx::Result<()> {
    for statement in [
        "DELETE FROM user_showcase_games WHERE user_id = ?1",
        "DELETE FROM user_activity_history WHERE user_id = ?1",
        "DELETE FROM user_activity_time WHERE user_id = ?1",
        "UPDATE users SET pronouns = NULL, theme_primary = NULL, theme_accent = NULL,
             avatar_decoration = NULL, profile_effect = NULL, nameplate = NULL,
             hide_activity_badges = 0, active_tag_guild_id = NULL, profile_frame = NULL,
             name_font = NULL, name_color = NULL, name_gradient = NULL,
             custom_decoration_id = NULL, badge_layout_json = NULL,
             entrance_builtin = NULL, entrance_sound_id = NULL
         WHERE id = ?1",
    ] {
        sqlx::query(statement)
            .bind(user_id.as_u64() as i64)
            .execute(&mut **tx)
            .await?;
    }
    super::connections::erase(tx, user_id).await
}
