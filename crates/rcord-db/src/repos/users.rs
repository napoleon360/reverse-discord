use rcord_proto::canonical::canonical_username;
use rcord_proto::full_profile::{
    known_decoration, known_effect, known_nameplate, ProfileTheme, UserCosmetics,
};
use rcord_proto::gateway::PresenceStatus;
use rcord_proto::identity::{
    known_frame, stored_name_style, stored_tag, ActiveTag, CustomDecoration,
};
use rcord_proto::ids::{ChannelId, GuildId, Snowflake, UserId};
use rcord_proto::lookalike::NameShape;
use rcord_proto::presence::CustomStatus;
use rcord_proto::rest::User;
use rcord_proto::social::{MutualGuild, UpdateProfileRequest};
use sqlx::SqlitePool;
use std::collections::HashMap;

pub const MUTUAL_FRIENDS_MAX: i64 = 100;

#[derive(sqlx::FromRow)]
struct CosmeticsRow {
    id: i64,
    theme_primary: Option<i64>,
    theme_accent: Option<i64>,
    avatar_decoration: Option<String>,
    profile_effect: Option<String>,
    nameplate: Option<String>,
    profile_frame: Option<String>,
    name_font: Option<String>,
    name_color: Option<i64>,
    name_gradient: Option<i64>,
    decoration_id: Option<i64>,
    decoration_animated: Option<i64>,
    tag_guild_id: Option<i64>,
    tag_text: Option<String>,
    tag_badge: Option<String>,
    tag_color: Option<i64>,
}

const COSMETIC_SELECT: &str = "SELECT u.id, u.theme_primary, u.theme_accent, u.avatar_decoration,
        u.profile_effect, u.nameplate, u.profile_frame, u.name_font, u.name_color, u.name_gradient,
        d.id AS decoration_id, d.animated AS decoration_animated,
        tg.id AS tag_guild_id, tg.tag_text, tg.tag_badge, tg.tag_color
     FROM users u
     LEFT JOIN decoration_assets d ON d.id = u.custom_decoration_id
     LEFT JOIN guilds tg ON tg.id = u.active_tag_guild_id AND tg.tag_text IS NOT NULL
         AND EXISTS (SELECT 1 FROM guild_members tm WHERE tm.guild_id = tg.id AND tm.user_id = u.id)";

fn theme_color(raw: Option<i64>) -> Option<u32> {
    raw.and_then(|value| u32::try_from(value).ok())
        .filter(|value| *value <= 0x00FF_FFFF)
}

pub fn stored_theme(primary: Option<i64>, accent: Option<i64>) -> Option<ProfileTheme> {
    theme_color(primary)
        .zip(theme_color(accent))
        .map(|(primary, accent)| ProfileTheme { primary, accent })
}

pub fn served_decoration(id: i64, animated: bool) -> CustomDecoration {
    let id = Snowflake::from_u64(id as u64);
    CustomDecoration {
        id,
        url: format!("/api/v1/decorations/{id}/image"),
        still_url: format!("/api/v1/decorations/{id}/still"),
        animated,
    }
}

fn map_cosmetics(row: CosmeticsRow) -> (UserId, UserCosmetics) {
    let tag = row.tag_guild_id.and_then(|guild_id| {
        stored_tag(row.tag_text, row.tag_badge, row.tag_color).map(|tag| ActiveTag {
            guild_id: GuildId::from_u64(guild_id as u64),
            text: tag.text,
            badge: tag.badge,
            color: tag.color,
        })
    });
    (
        UserId::from_u64(row.id as u64),
        UserCosmetics {
            theme: stored_theme(row.theme_primary, row.theme_accent),
            avatar_decoration: known_decoration(row.avatar_decoration),
            profile_effect: known_effect(row.profile_effect),
            nameplate: known_nameplate(row.nameplate),
            profile_frame: known_frame(row.profile_frame),
            display_name_style: stored_name_style(row.name_font, row.name_color, row.name_gradient),
            custom_decoration: row
                .decoration_id
                .map(|id| served_decoration(id, row.decoration_animated.unwrap_or(0) != 0)),
            tag,
        },
    )
}

pub async fn cosmetics_of(pool: &SqlitePool, id: UserId) -> sqlx::Result<UserCosmetics> {
    let row = sqlx::query_as::<_, CosmeticsRow>(&format!(
        "{COSMETIC_SELECT} WHERE u.id = ? AND u.deleted_at IS NULL"
    ))
    .bind(id.as_u64() as i64)
    .fetch_optional(pool)
    .await?;
    Ok(row.map(|row| map_cosmetics(row).1).unwrap_or_default())
}

pub async fn cosmetics_in_guild(
    pool: &SqlitePool,
    guild_id: GuildId,
) -> sqlx::Result<HashMap<UserId, UserCosmetics>> {
    let rows = sqlx::query_as::<_, CosmeticsRow>(&format!(
        "{COSMETIC_SELECT}
         JOIN guild_members m ON m.user_id = u.id
         WHERE m.guild_id = ? AND u.deleted_at IS NULL"
    ))
    .bind(guild_id.as_u64() as i64)
    .fetch_all(pool)
    .await?;
    Ok(rows.into_iter().map(map_cosmetics).collect())
}

pub async fn cosmetics_for(
    pool: &SqlitePool,
    ids: &[UserId],
) -> sqlx::Result<HashMap<UserId, UserCosmetics>> {
    if ids.is_empty() {
        return Ok(HashMap::new());
    }
    let rows = sqlx::query_as::<_, CosmeticsRow>(&format!(
        "{COSMETIC_SELECT}
         WHERE u.id IN (SELECT value FROM json_each(?)) AND u.deleted_at IS NULL"
    ))
    .bind(super::id_list(ids))
    .fetch_all(pool)
    .await?;
    Ok(rows.into_iter().map(map_cosmetics).collect())
}

pub async fn dress_all<'a>(
    pool: &SqlitePool,
    users: impl IntoIterator<Item = &'a mut User>,
) -> sqlx::Result<()> {
    let users: Vec<&mut User> = users.into_iter().collect();
    let mut ids: Vec<UserId> = users.iter().map(|user| user.id).collect();
    ids.sort_unstable();
    ids.dedup();
    let cosmetics = cosmetics_for(pool, &ids).await?;
    for user in users {
        user.cosmetics = Some(cosmetics.get(&user.id).cloned().unwrap_or_default());
    }
    Ok(())
}

pub async fn with_cosmetics(pool: &SqlitePool, user: User) -> sqlx::Result<User> {
    let cosmetics = cosmetics_of(pool, user.id).await?;
    Ok(User {
        cosmetics: Some(cosmetics),
        ..user
    })
}

pub async fn members_with_cosmetics(
    pool: &SqlitePool,
    guild_id: GuildId,
    members: Vec<User>,
) -> sqlx::Result<Vec<User>> {
    let mut cosmetics = cosmetics_in_guild(pool, guild_id).await?;
    Ok(members
        .into_iter()
        .map(|user| {
            let found = cosmetics.remove(&user.id).unwrap_or_default();
            User {
                cosmetics: Some(found),
                ..user
            }
        })
        .collect())
}

pub(crate) type UserColumns = (
    i64,
    String,
    Option<String>,
    Option<String>,
    Option<String>,
    Option<String>,
);

pub(crate) type UserRow = (
    i64,
    String,
    Option<String>,
    Option<String>,
    Option<String>,
    Option<String>,
    i64,
    i64,
);

type CredentialRow = (
    i64,
    String,
    String,
    Option<String>,
    Option<String>,
    Option<String>,
    Option<String>,
    i64,
    i64,
);

pub(crate) fn map_columns(row: UserColumns) -> User {
    let (id, username, display_name, avatar_url, banner_url, bio) = row;
    User {
        id: UserId::from_u64(id as u64),
        username,
        display_name,
        avatar_url,
        banner_url,
        bio,
        custom_status: None,
        bot: false,
        system: false,
        official: false,
        cosmetics: None,
    }
}

pub(crate) fn map_user(row: UserRow) -> User {
    let (id, username, display_name, avatar_url, banner_url, bio, is_bot, is_system) = row;
    User {
        bot: is_bot != 0,
        system: is_system != 0,
        official: is_bot >= 2,
        ..map_columns((id, username, display_name, avatar_url, banner_url, bio))
    }
}

pub async fn insert(
    pool: &SqlitePool,
    id: UserId,
    username: &str,
    password_hash: &str,
) -> sqlx::Result<()> {
    sqlx::query(
        "INSERT INTO users (id, username, username_canonical, password_hash) VALUES (?, ?, ?, ?)",
    )
    .bind(id.as_u64() as i64)
    .bind(username)
    .bind(canonical_username(username))
    .bind(password_hash)
    .execute(pool)
    .await?;
    Ok(())
}

pub async fn canonical_taken(pool: &SqlitePool, username: &str) -> sqlx::Result<bool> {
    let found = sqlx::query_scalar::<_, i64>(
        "SELECT 1 FROM users WHERE username_canonical = ? OR username = ? COLLATE NOCASE LIMIT 1",
    )
    .bind(canonical_username(username))
    .bind(username)
    .fetch_optional(pool)
    .await?;
    Ok(found.is_some())
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Bearer {
    Newcomer,
    Person(UserId),
    Robot { owner: UserId },
}

pub async fn twin_exists(
    executor: &mut sqlx::SqliteConnection,
    name: &str,
    bearer: Bearer,
) -> sqlx::Result<bool> {
    let shape = NameShape::of(name);
    let spared = match bearer {
        Bearer::Newcomer => None,
        Bearer::Person(id) | Bearer::Robot { owner: id } => Some(id.as_u64() as i64),
    };
    let people = sqlx::query_as::<_, (i64, String)>(
        "SELECT id, username FROM users WHERE is_bot = 0 AND deleted_at IS NULL",
    )
    .fetch_all(&mut *executor)
    .await?;
    if people
        .iter()
        .any(|(id, taken)| spared != Some(*id) && shape.resembles(&NameShape::of(taken)))
    {
        return Ok(true);
    }
    let robots = sqlx::query_as::<_, (i64, String)>("SELECT owner_id, name FROM applications")
        .fetch_all(&mut *executor)
        .await?;
    let robot = matches!(bearer, Bearer::Robot { .. });
    let spelled = canonical_username(name);
    Ok(robots.iter().any(|(owner, taken)| {
        spared != Some(*owner)
            && shape.resembles(&NameShape::of(taken))
            && !(robot && canonical_username(taken) == spelled)
    }))
}

pub async fn name_twin(pool: &SqlitePool, name: &str, bearer: Bearer) -> sqlx::Result<bool> {
    let mut connection = pool.acquire().await?;
    twin_exists(&mut connection, name, bearer).await
}

#[derive(Clone, Copy, Debug)]
pub struct NewAccount<'a> {
    pub id: UserId,
    pub username: &'a str,
    pub password_hash: &'a str,
    pub protected: bool,
}

pub(super) async fn write_account(
    executor: &mut sqlx::SqliteConnection,
    account: &NewAccount<'_>,
) -> sqlx::Result<()> {
    sqlx::query(
        "INSERT INTO users (id, username, username_canonical, password_hash) VALUES (?, ?, ?, ?)",
    )
    .bind(account.id.as_u64() as i64)
    .bind(account.username)
    .bind(canonical_username(account.username))
    .bind(account.password_hash)
    .execute(&mut *executor)
    .await?;
    if account.protected {
        super::safety::protect_new_account(executor, account.id).await?;
    }
    Ok(())
}

pub async fn register(pool: &SqlitePool, account: &NewAccount<'_>) -> sqlx::Result<bool> {
    let mut tx = super::begin_immediate(pool).await?;
    if twin_exists(&mut tx, account.username, Bearer::Newcomer).await? {
        tx.rollback().await?;
        return Ok(false);
    }
    write_account(&mut tx, account).await?;
    tx.commit().await?;
    Ok(true)
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct NameBearer {
    pub id: UserId,
    pub name: String,
    pub robot: bool,
}

pub async fn can_list_twin_names(pool: &SqlitePool) -> sqlx::Result<bool> {
    sqlx::query_scalar::<_, bool>(
        "SELECT (SELECT COUNT(*) FROM pragma_table_info('users')
                 WHERE name IN ('id', 'username', 'is_bot', 'deleted_at')) = 4
            AND (SELECT COUNT(*) FROM pragma_table_info('applications')
                 WHERE name IN ('bot_user_id', 'name')) = 2",
    )
    .fetch_one(pool)
    .await
}

pub async fn twin_names(pool: &SqlitePool) -> sqlx::Result<Vec<(NameBearer, NameBearer)>> {
    let bearers: Vec<(NameBearer, NameShape)> = sqlx::query_as::<_, (i64, String, bool)>(
        "SELECT id, username, 0 FROM users WHERE is_bot = 0 AND deleted_at IS NULL
         UNION ALL
         SELECT bot_user_id, name, 1 FROM applications
         ORDER BY 1",
    )
    .fetch_all(pool)
    .await?
    .into_iter()
    .map(|(id, name, robot)| {
        let shape = NameShape::of(&name);
        let id = Snowflake::from_u64(id as u64);
        (NameBearer { id, name, robot }, shape)
    })
    .collect();
    let mut known: HashMap<&str, Vec<usize>> = HashMap::new();
    let mut pairs = Vec::new();
    for (later, (bearer, shape)) in bearers.iter().enumerate() {
        let mut earlier: Vec<usize> = shape
            .keys()
            .iter()
            .filter_map(|key| known.get(key))
            .flatten()
            .copied()
            .collect();
        earlier.sort_unstable();
        earlier.dedup();
        for first in earlier {
            let first = &bearers[first].0;
            if !(first.robot
                && bearer.robot
                && canonical_username(&first.name) == canonical_username(&bearer.name))
            {
                pairs.push((first.clone(), bearer.clone()));
            }
        }
        let [written, lowered] = shape.keys();
        known.entry(written).or_default().push(later);
        if lowered != written {
            known.entry(lowered).or_default().push(later);
        }
    }
    Ok(pairs)
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum UsernameChange {
    Changed { changed_at: i64 },
    Cooldown { next_change_at: i64 },
    Taken,
    Twin,
    Unknown,
}

pub async fn change_username(
    pool: &SqlitePool,
    id: UserId,
    username: &str,
    now: i64,
    cooldown_secs: i64,
) -> sqlx::Result<UsernameChange> {
    let raw_id = id.as_u64() as i64;
    let canonical = canonical_username(username);
    let mut tx = super::begin_immediate(pool).await?;
    let current = sqlx::query_as::<_, (Option<i64>, String)>(
        "SELECT username_changed_at, username FROM users
         WHERE id = ? AND deleted_at IS NULL AND is_system = 0 AND is_bot = 0",
    )
    .bind(raw_id)
    .fetch_optional(&mut *tx)
    .await?;
    let Some((changed_at, previous)) = current else {
        tx.rollback().await?;
        return Ok(UsernameChange::Unknown);
    };
    if let Some(changed_at) = changed_at {
        let next_change_at = changed_at.saturating_add(cooldown_secs);
        if next_change_at > now {
            tx.rollback().await?;
            return Ok(UsernameChange::Cooldown { next_change_at });
        }
    }
    let taken = sqlx::query_scalar::<_, i64>(
        "SELECT 1 FROM users
         WHERE id <> ? AND (username_canonical = ? OR username = ? COLLATE NOCASE) LIMIT 1",
    )
    .bind(raw_id)
    .bind(&canonical)
    .bind(username)
    .fetch_optional(&mut *tx)
    .await?
    .is_some();
    if taken {
        tx.rollback().await?;
        return Ok(UsernameChange::Taken);
    }
    if canonical_username(&previous) != canonical
        && twin_exists(&mut tx, username, Bearer::Person(id)).await?
    {
        tx.rollback().await?;
        return Ok(UsernameChange::Twin);
    }
    sqlx::query(
        "UPDATE users SET username = ?, username_canonical = ?, username_changed_at = ?
         WHERE id = ?",
    )
    .bind(username)
    .bind(&canonical)
    .bind(now)
    .bind(raw_id)
    .execute(&mut *tx)
    .await?;
    tx.commit().await?;
    Ok(UsernameChange::Changed { changed_at: now })
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct CanonicalBackfill {
    pub filled: u64,
    pub collisions: Vec<UserId>,
}

pub async fn backfill_canonical_usernames(pool: &SqlitePool) -> sqlx::Result<CanonicalBackfill> {
    let pending = sqlx::query_as::<_, (i64, String)>(
        "SELECT id, username FROM users WHERE username_canonical IS NULL ORDER BY id",
    )
    .fetch_all(pool)
    .await?;
    let mut report = CanonicalBackfill::default();
    for (id, username) in pending {
        let canonical = canonical_username(&username);
        let updated = sqlx::query(
            "UPDATE users SET username_canonical = ?1
             WHERE id = ?2 AND username_canonical IS NULL
               AND NOT EXISTS (SELECT 1 FROM users WHERE username_canonical = ?1)",
        )
        .bind(&canonical)
        .bind(id)
        .execute(pool)
        .await?;
        if updated.rows_affected() == 1 {
            report.filled += 1;
        } else {
            report.collisions.push(UserId::from_u64(id as u64));
        }
    }
    Ok(report)
}

pub async fn find_by_username(
    pool: &SqlitePool,
    username: &str,
) -> sqlx::Result<Option<(User, String)>> {
    let row = sqlx::query_as::<_, CredentialRow>(
        "SELECT id, username, password_hash, display_name, avatar_path, banner_path, bio, is_bot + 2 * is_official, is_system
         FROM users WHERE username = ? COLLATE NOCASE",
    )
    .bind(username)
    .fetch_optional(pool)
    .await?;

    Ok(row.map(
        |(id, username, hash, display_name, avatar_url, banner_url, bio, is_bot, is_system)| {
            let user = map_user((
                id,
                username,
                display_name,
                avatar_url,
                banner_url,
                bio,
                is_bot,
                is_system,
            ));
            (user, hash)
        },
    ))
}

pub async fn find_by_id(pool: &SqlitePool, id: UserId) -> sqlx::Result<Option<User>> {
    let row = sqlx::query_as::<_, UserRow>(
        "SELECT id, username, display_name, avatar_path, banner_path, bio, is_bot + 2 * is_official, is_system
         FROM users WHERE id = ?",
    )
    .bind(id.as_u64() as i64)
    .fetch_optional(pool)
    .await?;
    Ok(row.map(map_user))
}

pub async fn with_own_status(pool: &SqlitePool, user: User) -> sqlx::Result<User> {
    let custom_status =
        sqlx::query_scalar::<_, Option<String>>("SELECT custom_status FROM users WHERE id = ?")
            .bind(user.id.as_u64() as i64)
            .fetch_optional(pool)
            .await?
            .flatten();
    Ok(User {
        custom_status,
        ..user
    })
}

pub async fn by_ids(pool: &SqlitePool, ids: &[UserId]) -> sqlx::Result<Vec<User>> {
    if ids.is_empty() {
        return Ok(Vec::new());
    }
    let rows = sqlx::query_as::<_, UserRow>(
        "SELECT id, username, display_name, avatar_path, banner_path, bio, is_bot + 2 * is_official, is_system
         FROM users WHERE id IN (SELECT value FROM json_each(?))",
    )
    .bind(super::id_list(ids))
    .fetch_all(pool)
    .await?;
    let mut found: Vec<User> = rows.into_iter().map(map_user).collect();
    dress_all(pool, found.iter_mut()).await?;
    Ok(found)
}

pub async fn password_hash(pool: &SqlitePool, id: UserId) -> sqlx::Result<Option<String>> {
    let row = sqlx::query_as::<_, (String,)>(
        "SELECT password_hash FROM users WHERE id = ? AND deleted_at IS NULL",
    )
    .bind(id.as_u64() as i64)
    .fetch_optional(pool)
    .await?;
    Ok(row.map(|(hash,)| hash))
}

pub async fn replace_password(
    pool: &SqlitePool,
    id: UserId,
    password_hash: &str,
    kept_token: Option<&str>,
) -> sqlx::Result<Option<u64>> {
    let mut tx = super::begin_immediate(pool).await?;
    let kept = kept_token.map(super::sessions::token_hash);
    let updated = sqlx::query(
        "UPDATE users SET password_hash = ?1
         WHERE id = ?2 AND deleted_at IS NULL
           AND (?3 IS NULL OR EXISTS (SELECT 1 FROM sessions s
                                      WHERE s.user_id = ?2 AND s.token_hash = ?3 AND s.revoked = 0))",
    )
    .bind(password_hash)
    .bind(id.as_u64() as i64)
    .bind(kept.as_deref())
    .execute(&mut *tx)
    .await?;
    if updated.rows_affected() != 1 {
        tx.rollback().await?;
        return Ok(None);
    }
    let revoked = sqlx::query(
        "UPDATE sessions SET revoked = 1
         WHERE user_id = ? AND token_hash IS NOT ? AND revoked = 0
           AND expires_at > CAST(strftime('%s', 'now') AS INTEGER)",
    )
    .bind(id.as_u64() as i64)
    .bind(kept)
    .execute(&mut *tx)
    .await?;
    tx.commit().await?;
    Ok(Some(revoked.rows_affected()))
}

pub async fn presence_status(pool: &SqlitePool, id: UserId) -> sqlx::Result<PresenceStatus> {
    let row = sqlx::query_as::<_, (String,)>("SELECT presence_status FROM users WHERE id = ?")
        .bind(id.as_u64() as i64)
        .fetch_optional(pool)
        .await?;
    Ok(row
        .and_then(|(raw,)| PresenceStatus::parse(&raw))
        .unwrap_or_default())
}

pub async fn set_presence_status(
    pool: &SqlitePool,
    id: UserId,
    status: PresenceStatus,
) -> sqlx::Result<bool> {
    let updated =
        sqlx::query("UPDATE users SET presence_status = ? WHERE id = ? AND deleted_at IS NULL")
            .bind(status.as_str())
            .bind(id.as_u64() as i64)
            .execute(pool)
            .await?;
    Ok(updated.rows_affected() == 1)
}

pub async fn custom_status(pool: &SqlitePool, id: UserId) -> sqlx::Result<Option<CustomStatus>> {
    let row = sqlx::query_as::<_, (Option<String>, Option<String>, Option<i64>)>(
        "SELECT custom_status_text, custom_status_emoji, custom_status_expires_at
         FROM users WHERE id = ? AND deleted_at IS NULL",
    )
    .bind(id.as_u64() as i64)
    .fetch_optional(pool)
    .await?;
    Ok(row.and_then(|(text, emoji, expires_at)| {
        let status = CustomStatus {
            text,
            emoji,
            expires_at,
        };
        (!status.is_empty()).then_some(status)
    }))
}

pub async fn set_custom_status(
    pool: &SqlitePool,
    id: UserId,
    status: Option<&CustomStatus>,
) -> sqlx::Result<bool> {
    let text = status.and_then(|kept| kept.text.clone());
    let emoji = status.and_then(|kept| kept.emoji.clone());
    let expires_at = status.and_then(|kept| kept.expires_at);
    let updated = sqlx::query(
        "UPDATE users SET custom_status = ?1, custom_status_text = ?1,
             custom_status_emoji = ?2, custom_status_expires_at = ?3
         WHERE id = ?4 AND deleted_at IS NULL",
    )
    .bind(text)
    .bind(emoji)
    .bind(expires_at)
    .bind(id.as_u64() as i64)
    .execute(pool)
    .await?;
    Ok(updated.rows_affected() == 1)
}

pub async fn expire_custom_statuses(pool: &SqlitePool, now: i64) -> sqlx::Result<Vec<UserId>> {
    let rows = sqlx::query_as::<_, (i64,)>(
        "UPDATE users SET custom_status = NULL, custom_status_text = NULL,
             custom_status_emoji = NULL, custom_status_expires_at = NULL
         WHERE custom_status_expires_at IS NOT NULL AND custom_status_expires_at <= ?
         RETURNING id",
    )
    .bind(now)
    .fetch_all(pool)
    .await?;
    Ok(rows
        .into_iter()
        .map(|(id,)| UserId::from_u64(id as u64))
        .collect())
}

pub async fn avatar_path(pool: &SqlitePool, id: UserId) -> sqlx::Result<Option<String>> {
    let row = sqlx::query_as::<_, (Option<String>,)>("SELECT avatar_path FROM users WHERE id = ?")
        .bind(id.as_u64() as i64)
        .fetch_optional(pool)
        .await?;
    Ok(row.and_then(|(path,)| path))
}

pub async fn banner_path(pool: &SqlitePool, id: UserId) -> sqlx::Result<Option<String>> {
    let row = sqlx::query_as::<_, (Option<String>,)>("SELECT banner_path FROM users WHERE id = ?")
        .bind(id.as_u64() as i64)
        .fetch_optional(pool)
        .await?;
    Ok(row.and_then(|(path,)| path))
}

pub async fn update_profile(
    pool: &SqlitePool,
    id: UserId,
    update: &UpdateProfileRequest,
) -> sqlx::Result<Option<User>> {
    let row = sqlx::query_as::<_, UserRow>(
        "UPDATE users SET
             display_name = CASE WHEN ? THEN ? ELSE display_name END,
             avatar_path = CASE WHEN ? THEN ? ELSE avatar_path END,
             banner_path = CASE WHEN ? THEN ? ELSE banner_path END,
             bio = CASE WHEN ? THEN ? ELSE bio END,
             custom_status = CASE WHEN ?9 THEN ?10 ELSE custom_status END,
             custom_status_text = CASE WHEN ?9 THEN ?10 ELSE custom_status_text END,
             custom_status_expires_at = CASE WHEN ?9 THEN NULL ELSE custom_status_expires_at END
         WHERE id = ?11
         RETURNING id, username, display_name, avatar_path, banner_path, bio, is_bot + 2 * is_official, is_system",
    )
    .bind(update.display_name.is_some())
    .bind(update.display_name.clone().flatten())
    .bind(update.avatar_url.is_some())
    .bind(update.avatar_url.clone().flatten())
    .bind(update.banner_url.is_some())
    .bind(update.banner_url.clone().flatten())
    .bind(update.bio.is_some())
    .bind(update.bio.clone().flatten())
    .bind(update.custom_status.is_some())
    .bind(update.custom_status.clone().flatten())
    .bind(id.as_u64() as i64)
    .fetch_optional(pool)
    .await?;
    Ok(row.map(map_user))
}

pub async fn profile_visible(
    pool: &SqlitePool,
    viewer: UserId,
    target: UserId,
) -> sqlx::Result<bool> {
    let viewer = viewer.as_u64() as i64;
    let row = sqlx::query_as::<_, (i64,)>(
        "SELECT 1 FROM users t
         WHERE t.id = ?1
           AND (t.id = ?2
                OR t.deleted_at IS NOT NULL
                OR t.is_system = 1
                OR EXISTS (SELECT 1 FROM relationships r
                           WHERE r.user_id = ?2 AND r.target_id = t.id AND r.kind = 'friend')
                OR EXISTS (SELECT 1 FROM guild_members a
                           JOIN guild_members b ON b.guild_id = a.guild_id
                           WHERE a.user_id = ?2 AND b.user_id = t.id))",
    )
    .bind(target.as_u64() as i64)
    .bind(viewer)
    .fetch_optional(pool)
    .await?;
    Ok(row.is_some())
}

pub async fn mutual_guilds(
    pool: &SqlitePool,
    viewer: UserId,
    target: UserId,
) -> sqlx::Result<Vec<MutualGuild>> {
    let rows = sqlx::query_as::<_, (i64, String, Option<String>)>(
        "SELECT g.id, g.name, g.icon_path
         FROM guilds g
         JOIN guild_members a ON a.guild_id = g.id AND a.user_id = ?
         JOIN guild_members b ON b.guild_id = g.id AND b.user_id = ?
         ORDER BY g.name COLLATE NOCASE, g.id",
    )
    .bind(viewer.as_u64() as i64)
    .bind(target.as_u64() as i64)
    .fetch_all(pool)
    .await?;
    Ok(rows
        .into_iter()
        .map(|(id, name, icon_url)| MutualGuild {
            id: GuildId::from_u64(id as u64),
            name,
            icon_url,
        })
        .collect())
}

pub async fn mutual_friends(
    pool: &SqlitePool,
    viewer: UserId,
    target: UserId,
) -> sqlx::Result<Vec<User>> {
    let rows = sqlx::query_as::<_, UserRow>(
        "SELECT u.id, u.username, u.display_name, u.avatar_path, u.banner_path, u.bio, u.is_bot + 2 * u.is_official, u.is_system
         FROM relationships mine
         JOIN relationships theirs
           ON theirs.target_id = mine.target_id AND theirs.user_id = ? AND theirs.kind = 'friend'
         JOIN users u ON u.id = mine.target_id
         WHERE mine.user_id = ? AND mine.kind = 'friend' AND u.deleted_at IS NULL
         ORDER BY u.username COLLATE NOCASE
         LIMIT ?",
    )
    .bind(target.as_u64() as i64)
    .bind(viewer.as_u64() as i64)
    .bind(MUTUAL_FRIENDS_MAX)
    .fetch_all(pool)
    .await?;
    Ok(rows.into_iter().map(map_user).collect())
}

pub async fn authored_channels(
    pool: &SqlitePool,
    viewer: UserId,
    author: UserId,
    limit: i64,
) -> sqlx::Result<Vec<(GuildId, ChannelId)>> {
    let rows = sqlx::query_as::<_, (i64, i64)>(
        "SELECT DISTINCT c.guild_id, m.channel_id
         FROM messages m
         JOIN channels c ON c.id = m.channel_id
         JOIN guild_members gm ON gm.guild_id = c.guild_id AND gm.user_id = ?
         WHERE m.author_id = ? AND m.deleted = 0
         LIMIT ?",
    )
    .bind(viewer.as_u64() as i64)
    .bind(author.as_u64() as i64)
    .bind(limit)
    .fetch_all(pool)
    .await?;
    Ok(rows
        .into_iter()
        .map(|(guild, channel)| {
            (
                GuildId::from_u64(guild as u64),
                ChannelId::from_u64(channel as u64),
            )
        })
        .collect())
}

pub async fn created_within(pool: &SqlitePool, seconds: i64) -> sqlx::Result<i64> {
    let (count,) = sqlx::query_as::<_, (i64,)>(
        "SELECT COUNT(*) FROM users WHERE is_bot = 0 AND is_system = 0 AND created_at > datetime('now', ?)",
    )
    .bind(format!("-{} seconds", seconds.max(0)))
    .fetch_one(pool)
    .await?;
    Ok(count)
}
