use super::roles::{effective_permissions, layered_overwrites, MemberAccess};
use super::safety::Standing;
use rcord_proto::ids::{ChannelId, GuildId, RoleId, SessionId, Snowflake, UserId};
use rcord_proto::rest::ChannelType;
use rcord_proto::social::{ChannelOverwrite, OverwriteTarget};
use rcord_proto::Permissions;
use sqlx::sqlite::{SqlitePool, SqliteRow};
use sqlx::{Row, SqliteConnection};
use std::collections::{BTreeMap, BTreeSet, HashMap, HashSet};
use std::future::Future;
use std::pin::Pin;
use std::sync::Arc;

pub const STATEMENTS: usize = 10;

pub type Pace = Arc<dyn Fn(usize) -> Paced + Send + Sync>;
pub type Paced = Pin<Box<dyn Future<Output = sqlx::Result<()>> + Send>>;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Damaged;

pub type Read<T> = Result<T, Damaged>;

type Pair = (u64, u64);

#[derive(Clone, Debug, Default)]
pub struct Wanted {
    sessions: BTreeSet<SessionId>,
    bots: BTreeSet<String>,
    rooms: BTreeSet<(GuildId, ChannelId, UserId)>,
    calls: BTreeSet<ChannelId>,
}

impl Wanted {
    pub fn session(&mut self, session: SessionId) {
        self.sessions.insert(session);
    }

    pub fn bot(&mut self, token_hash: &str) {
        self.bots.insert(token_hash.to_owned());
    }

    pub fn room(&mut self, guild_id: GuildId, channel_id: ChannelId, user_id: UserId) {
        self.rooms.insert((guild_id, channel_id, user_id));
    }

    pub fn call(&mut self, dm_id: ChannelId) {
        self.calls.insert(dm_id);
    }
}

#[derive(Clone, Copy, Debug)]
struct Holder {
    user_id: UserId,
    revoked: bool,
    expires_at: i64,
    closed: bool,
}

#[derive(Clone, Copy, Debug)]
pub struct Room {
    pub guild_id: GuildId,
    pub kind: ChannelType,
    pub user_limit: u32,
    pub generator: bool,
    pub sealed: Read<bool>,
    nsfw: Read<bool>,
    parent: Option<u64>,
    owner: Read<Option<u64>>,
    everyone: Read<u64>,
}

#[derive(Clone, Debug)]
pub struct Member {
    pub server_mute: Read<bool>,
    pub server_deaf: Read<bool>,
    pub timed_out_until: Read<Option<i64>>,
    pub screening_pending: Read<bool>,
    pub held_until: Read<Option<i64>>,
    standing: Read<Standing>,
    roles: Read<Vec<(u64, u64)>>,
}

#[derive(Clone, Debug, Default)]
pub struct Call {
    pub group: bool,
    pub saved_notes: bool,
    pub encrypted: bool,
    pub sealed: bool,
    pub with_system: bool,
    pub recipients: Vec<UserId>,
    blocked: HashSet<Pair>,
}

impl Call {
    pub fn blocked_between(&self, left: UserId, right: UserId) -> bool {
        let (left, right) = (left.as_u64(), right.as_u64());
        self.blocked.contains(&(left, right)) || self.blocked.contains(&(right, left))
    }
}

#[derive(Debug, Default)]
pub struct Facts {
    sessions: HashMap<SessionId, Read<Holder>>,
    bots: HashMap<String, Read<Option<UserId>>>,
    rooms: HashMap<ChannelId, Read<Room>>,
    members: HashMap<Pair, Read<Member>>,
    overwrites: HashMap<Pair, Read<ChannelOverwrite>>,
    unreadable_overwrites: HashSet<u64>,
    speakers: HashMap<Pair, Read<bool>>,
    calls: HashMap<ChannelId, Read<Call>>,
    strays: HashSet<u64>,
    unread: Vec<Part>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Part {
    Sessions,
    Bots,
    Rooms,
    Calls,
}

#[derive(Debug)]
pub struct Loaded {
    pub facts: Facts,
    pub broken: Option<sqlx::Error>,
}

const SESSIONS: &str = "SELECT w.key, s.user_id, s.revoked, s.expires_at, u.is_disabled, u.deleted_at, u.id
 FROM json_each(?1) w CROSS JOIN sessions s ON s.id = w.value LEFT JOIN users u ON u.id = s.user_id";

const BOTS: &str = "SELECT w.key, a.bot_user_id, a.owner_id, u.is_bot, u.is_disabled, u.deleted_at,
   o.is_disabled, o.deleted_at, u.id, o.id
 FROM json_each(?1) w CROSS JOIN applications a ON a.bot_token_hash = w.value
 LEFT JOIN users u ON u.id = a.bot_user_id LEFT JOIN users o ON o.id = a.owner_id";

const ROOMS: &str = "SELECT w.key, c.guild_id,
   CASE WHEN EXISTS (SELECT 1 FROM forum_channels f WHERE f.channel_id = c.id) THEN 'forum'
        WHEN EXISTS (SELECT 1 FROM stage_channels s WHERE s.channel_id = c.id) THEN 'stage' ELSE c.kind END,
   c.parent_id, c.user_limit, c.is_temp_voice_generator, g.owner_id, e.guild_id, e.permissions, c.voice_encrypted, c.nsfw
 FROM json_each(?1) w CROSS JOIN channels c ON c.id = w.value
 LEFT JOIN guilds g ON g.id = c.guild_id LEFT JOIN roles e ON e.id = c.guild_id";

const MEMBERS: &str = "SELECT w.key, m.user_id, u.is_bot, CAST(strftime('%s', m.joined_at) AS INTEGER),
   s.server_mute, s.server_deaf, s.communication_disabled_until,
   p.user_id, r.hold_newcomers, r.since, r.until, g.owner_id,
   EXISTS (SELECT 1 FROM guild_members d WHERE d.guild_id = json_extract(w.value, '$[0]') AND d.user_id > 9223372036854775807)
     OR EXISTS (SELECT 1 FROM guild_members d WHERE d.guild_id > 9223372036854775807 AND d.user_id = json_extract(w.value, '$[1]')),
   EXISTS (SELECT 1 FROM guild_member_sanctions d WHERE d.guild_id = json_extract(w.value, '$[0]') AND d.user_id > 9223372036854775807)
     OR EXISTS (SELECT 1 FROM guild_member_sanctions d WHERE d.guild_id > 9223372036854775807 AND d.user_id = json_extract(w.value, '$[1]')),
   EXISTS (SELECT 1 FROM guild_screening_pending d WHERE d.guild_id = json_extract(w.value, '$[0]') AND d.user_id > 9223372036854775807)
     OR EXISTS (SELECT 1 FROM guild_screening_pending d WHERE d.guild_id > 9223372036854775807 AND d.user_id = json_extract(w.value, '$[1]')),
   COALESCE(y.protected, 0), y.age_confirmed_at IS NOT NULL, u.is_system
 FROM json_each(?1) w
 LEFT JOIN guild_members m ON m.guild_id = json_extract(w.value, '$[0]') AND m.user_id = json_extract(w.value, '$[1]')
 LEFT JOIN users u ON u.id = m.user_id
 LEFT JOIN guilds g ON g.id = m.guild_id
 LEFT JOIN guild_member_sanctions s ON s.guild_id = m.guild_id AND s.user_id = m.user_id
 LEFT JOIN guild_screening_pending p ON p.guild_id = m.guild_id AND p.user_id = m.user_id
 LEFT JOIN guild_raid_states r ON r.guild_id = m.guild_id
 LEFT JOIN account_safety y ON y.user_id = m.user_id";

const ROLES: &str = "SELECT w.key, (SELECT group_concat(
     CASE WHEN typeof(mr.role_id) <> 'integer' THEN '!'
          WHEN r.id IS NULL THEN mr.role_id || ',0'
          WHEN typeof(r.guild_id) <> 'integer' OR typeof(r.permissions) <> 'integer' THEN '!'
          WHEN r.guild_id <> mr.guild_id THEN mr.role_id || ',0'
          ELSE mr.role_id || ',' || r.permissions END, ';')
   FROM member_roles mr LEFT JOIN roles r ON r.id = mr.role_id
   WHERE mr.guild_id = json_extract(w.value, '$[0]') AND mr.user_id = json_extract(w.value, '$[1]')),
   EXISTS (SELECT 1 FROM member_roles d WHERE d.guild_id = json_extract(w.value, '$[0]') AND d.user_id > 9223372036854775807)
     OR EXISTS (SELECT 1 FROM member_roles d WHERE d.guild_id > 9223372036854775807 AND d.user_id = json_extract(w.value, '$[1]'))
 FROM json_each(?1) w";

const OVERWRITES: &str = "SELECT w.key, (SELECT group_concat(
     CASE WHEN typeof(o.allow_bits) <> 'integer' OR typeof(o.deny_bits) <> 'integer'
               OR o.target_kind NOT IN ('role', 'member') THEN o.target_id || ',!'
          ELSE o.target_id || ',' || o.target_kind || ',' || o.allow_bits || ',' || o.deny_bits END, ';')
   FROM json_each(w.value) t CROSS JOIN channel_overwrites o ON o.channel_id = CAST(w.key AS INTEGER) AND o.target_id = t.value),
   (SELECT group_concat(o.target_id || ',!', ';') FROM channel_overwrites o
    WHERE o.channel_id > 9223372036854775807 AND o.target_id IN (SELECT value FROM json_each(w.value))),
   EXISTS (SELECT 1 FROM channel_overwrites d WHERE d.channel_id = CAST(w.key AS INTEGER) AND d.target_id > 9223372036854775807)
 FROM json_each(?1) w";

const SPEAKERS: &str = "SELECT w.key,
   EXISTS (SELECT 1 FROM stage_speakers s WHERE s.channel_id = json_extract(w.value, '$[0]') AND s.user_id = json_extract(w.value, '$[1]')),
   EXISTS (SELECT 1 FROM stage_speakers d WHERE d.channel_id = json_extract(w.value, '$[0]') AND d.user_id > 9223372036854775807)
     OR EXISTS (SELECT 1 FROM stage_speakers d WHERE d.channel_id > 9223372036854775807 AND d.user_id = json_extract(w.value, '$[1]'))
 FROM json_each(?1) w";

const CALLS: &str =
    "SELECT w.key, d.is_group, d.saved_notes, d.is_encrypted, r.user_id, u.is_system, r.dm_id, d.call_encrypted
 FROM json_each(?1) w CROSS JOIN dm_channels d ON d.id = w.value
 LEFT JOIN dm_recipients r ON r.dm_id = d.id LEFT JOIN users u ON u.id = r.user_id
 UNION ALL
 SELECT -1, NULL, NULL, NULL, r.user_id, NULL, NULL, NULL FROM dm_recipients r WHERE r.dm_id > 9223372036854775807";

const BLOCKS: &str = "SELECT w.key, a.user_id, c.user_id, b.kind
 FROM json_each(?1) w CROSS JOIN dm_recipients a ON a.dm_id = w.value
 CROSS JOIN dm_recipients c ON c.dm_id = a.dm_id AND c.user_id <> a.user_id
 CROSS JOIN relationships b ON b.user_id = a.user_id AND b.target_id = c.user_id
 UNION ALL
 SELECT w.key, a.user_id, NULL, NULL
 FROM json_each(?1) w CROSS JOIN dm_recipients a ON a.dm_id = w.value
 WHERE EXISTS (SELECT 1 FROM relationships d WHERE d.user_id = a.user_id AND d.target_id > 9223372036854775807)
    OR EXISTS (SELECT 1 FROM relationships d WHERE d.user_id > 9223372036854775807 AND d.target_id = a.user_id)";

fn signed(id: u64) -> i64 {
    id as i64
}

fn listed(ids: impl IntoIterator<Item = u64>) -> String {
    let ids: Vec<i64> = ids.into_iter().map(signed).collect();
    serde_json::Value::from(ids).to_string()
}

fn paired(pairs: &[Pair]) -> String {
    let pairs: Vec<serde_json::Value> = pairs
        .iter()
        .map(|(left, right)| serde_json::json!([signed(*left), signed(*right)]))
        .collect();
    serde_json::Value::from(pairs).to_string()
}

fn field<'r, T>(row: &'r SqliteRow, at: usize) -> Read<T>
where
    T: sqlx::Decode<'r, sqlx::Sqlite> + sqlx::Type<sqlx::Sqlite>,
{
    row.try_get(at).map_err(|_| Damaged)
}

fn id(row: &SqliteRow, at: usize) -> Read<u64> {
    field::<i64>(row, at).map(|id| id as u64)
}

fn place<T: Clone>(asked: &[T], row: &SqliteRow) -> sqlx::Result<T> {
    let at: i64 = row.try_get(0)?;
    usize::try_from(at)
        .ok()
        .and_then(|at| asked.get(at).cloned())
        .ok_or_else(|| sqlx::Error::Protocol("a reading answered what nobody asked".into()))
}

struct Reader<'a> {
    connection: &'a mut SqliteConnection,
    pace: Option<&'a Pace>,
    statement: usize,
}

impl Reader<'_> {
    async fn rows(&mut self, sql: &'static str, asked: &str) -> sqlx::Result<Vec<SqliteRow>> {
        self.statement += 1;
        if let Some(pace) = self.pace {
            pace(self.statement).await?;
        }
        sqlx::query(sql)
            .bind(asked)
            .fetch_all(&mut *self.connection)
            .await
    }
}

pub async fn load(pool: &SqlitePool, wanted: &Wanted, pace: Option<&Pace>) -> sqlx::Result<Loaded> {
    if let Some(pace) = pace {
        pace(0).await?;
    }
    let mut image = pool.begin().await?;
    let mut reader = Reader {
        connection: &mut image,
        pace,
        statement: 0,
    };
    let mut facts = Facts::default();
    let mut broken = None;
    for part in [Part::Sessions, Part::Bots, Part::Rooms, Part::Calls] {
        if let Err(error) = facts.read_part(part, &mut reader, wanted).await {
            facts.unread.push(part);
            broken.get_or_insert(error);
        }
    }
    image.rollback().await?;
    Ok(Loaded { facts, broken })
}

fn holder(row: &SqliteRow) -> Read<Holder> {
    let user_id = UserId::from_u64(id(row, 1)?);
    let known = field::<Option<i64>>(row, 6)?.is_some();
    Ok(Holder {
        user_id,
        revoked: field(row, 2)?,
        expires_at: field(row, 3)?,
        closed: !known || closed(row, 4)?,
    })
}

fn closed(row: &SqliteRow, at: usize) -> Read<bool> {
    let disabled = field::<Option<bool>>(row, at)?.unwrap_or(true);
    Ok(disabled || field::<Option<i64>>(row, at + 1)?.is_some())
}

fn robot(row: &SqliteRow) -> Read<Option<UserId>> {
    let user_id = UserId::from_u64(id(row, 1)?);
    id(row, 2)?;
    let known = field::<Option<i64>>(row, 8)?.is_some() && field::<Option<i64>>(row, 9)?.is_some();
    if !known {
        return Ok(None);
    }
    let is_bot: bool = field(row, 3)?;
    let shut = closed(row, 4)? | closed(row, 6)?;
    Ok((is_bot && !shut).then_some(user_id))
}

fn room(row: &SqliteRow) -> Read<Room> {
    let guild = id(row, 1)?;
    let everyone = match field::<Option<i64>>(row, 7) {
        Ok(Some(owner)) if owner as u64 == guild => id(row, 8),
        Ok(_) => Ok(0),
        Err(damaged) => Err(damaged),
    };
    Ok(Room {
        guild_id: GuildId::from_u64(guild),
        kind: ChannelType::parse(&field::<String>(row, 2)?).ok_or(Damaged)?,
        parent: field::<Option<i64>>(row, 3)?.map(|parent| parent as u64),
        user_limit: u32::try_from(field::<i64>(row, 4)?).map_err(|_| Damaged)?,
        generator: field(row, 5)?,
        sealed: field(row, 9),
        nsfw: field(row, 10),
        owner: field::<Option<i64>>(row, 6).map(|owner| owner.map(|owner| owner as u64)),
        everyone,
    })
}

fn held(row: &SqliteRow, owner: bool) -> Read<Option<i64>> {
    if !field::<Option<bool>>(row, 8)?.unwrap_or(false) || owner {
        return Ok(None);
    }
    if field::<bool>(row, 2)? {
        return Ok(None);
    }
    let since: i64 = field(row, 9)?;
    let joined = field::<Option<i64>>(row, 3)?.ok_or(Damaged)?;
    if joined < since {
        return Ok(None);
    }
    field(row, 10).map(Some)
}

fn standing(row: &SqliteRow) -> Read<Standing> {
    let robot = field::<Option<bool>>(row, 2)?.unwrap_or(false)
        || field::<Option<bool>>(row, 17)?.unwrap_or(false);
    Ok(Standing::of(robot, field(row, 15)?, field(row, 16)?))
}

fn member(row: &SqliteRow) -> Read<Option<Member>> {
    let Some(user_id) = field::<Option<i64>>(row, 1)? else {
        return if field(row, 12)? {
            Err(Damaged)
        } else {
            Ok(None)
        };
    };
    let owner = field::<Option<i64>>(row, 11).map(|owner| owner == Some(user_id));
    let sanctioned =
        field::<bool>(row, 13).and_then(|lost| if lost { Err(Damaged) } else { Ok(()) });
    let flag = |at| {
        let found = field::<Option<bool>>(row, at)?;
        found.map_or(sanctioned.map(|()| false), Ok)
    };
    let until = match field::<Option<i64>>(row, 6) {
        Ok(None) if field::<Option<bool>>(row, 4) == Ok(None) => sanctioned.map(|()| None),
        found => found,
    };
    let screened = match field::<Option<i64>>(row, 7)? {
        Some(_) => owner.map(|owner| !owner),
        None if field(row, 14)? => Err(Damaged),
        None => Ok(false),
    };
    Ok(Some(Member {
        server_mute: flag(4),
        server_deaf: flag(5),
        timed_out_until: until,
        screening_pending: screened,
        held_until: owner.and_then(|owner| held(row, owner)),
        standing: standing(row),
        roles: Err(Damaged),
    }))
}

fn roles_held(row: &SqliteRow) -> Read<Vec<(u64, u64)>> {
    if field::<bool>(row, 2)? {
        return Err(Damaged);
    }
    let listed = field::<Option<String>>(row, 1)?.unwrap_or_default();
    let segments = listed.split(';').filter(|segment| !segment.is_empty());
    segments
        .map(|segment| {
            let (role, bits) = segment.split_once(',').ok_or(Damaged)?;
            Ok((number(role)?, number(bits)?))
        })
        .collect()
}

fn number(raw: &str) -> Read<u64> {
    raw.parse::<i64>()
        .map(|number| number as u64)
        .map_err(|_| Damaged)
}

fn overwrite(channel: u64, segment: &str) -> Read<(u64, Read<ChannelOverwrite>)> {
    let mut fields = segment.split(',');
    let mut next = || fields.next().ok_or(Damaged);
    let target = number(next()?)?;
    let decoded = (|| {
        let target_kind = OverwriteTarget::parse(next()?).ok_or(Damaged)?;
        Ok(ChannelOverwrite {
            channel_id: ChannelId::from_u64(channel),
            target_id: Snowflake::from_u64(target),
            target_kind,
            allow: Permissions::from_bits_truncate(number(next()?)?),
            deny: Permissions::from_bits_truncate(number(next()?)?),
        })
    })();
    Ok((target, decoded))
}

impl Facts {
    async fn read_part(
        &mut self,
        part: Part,
        reader: &mut Reader<'_>,
        wanted: &Wanted,
    ) -> sqlx::Result<()> {
        match part {
            Part::Sessions => self.read_sessions(reader, wanted).await,
            Part::Bots => self.read_bots(reader, wanted).await,
            Part::Rooms => {
                self.read_rooms(reader, wanted).await?;
                self.read_members(reader, wanted).await?;
                self.read_overwrites(reader, wanted).await?;
                self.read_speakers(reader, wanted).await
            }
            Part::Calls => self.read_calls(reader, wanted).await,
        }
    }

    fn known(&self, part: Part) -> Read<()> {
        if self.unread.contains(&part) {
            Err(Damaged)
        } else {
            Ok(())
        }
    }

    async fn read_sessions(
        &mut self,
        reader: &mut Reader<'_>,
        wanted: &Wanted,
    ) -> sqlx::Result<()> {
        let asked: Vec<SessionId> = wanted.sessions.iter().copied().collect();
        let list = listed(asked.iter().map(|session| session.as_u64()));
        for row in reader.rows(SESSIONS, &list).await? {
            self.sessions.insert(place(&asked, &row)?, holder(&row));
        }
        Ok(())
    }

    async fn read_bots(&mut self, reader: &mut Reader<'_>, wanted: &Wanted) -> sqlx::Result<()> {
        let asked: Vec<String> = wanted.bots.iter().cloned().collect();
        let list = serde_json::Value::from(asked.clone()).to_string();
        for row in reader.rows(BOTS, &list).await? {
            self.bots.insert(place(&asked, &row)?, robot(&row));
        }
        Ok(())
    }

    async fn read_rooms(&mut self, reader: &mut Reader<'_>, wanted: &Wanted) -> sqlx::Result<()> {
        let asked: Vec<ChannelId> = wanted
            .rooms
            .iter()
            .map(|(_, channel_id, _)| *channel_id)
            .collect::<BTreeSet<_>>()
            .into_iter()
            .collect();
        let list = listed(asked.iter().map(|channel| channel.as_u64()));
        for row in reader.rows(ROOMS, &list).await? {
            self.rooms.insert(place(&asked, &row)?, room(&row));
        }
        Ok(())
    }

    async fn read_members(&mut self, reader: &mut Reader<'_>, wanted: &Wanted) -> sqlx::Result<()> {
        let asked: Vec<Pair> = wanted
            .rooms
            .iter()
            .map(|(guild_id, _, user_id)| (guild_id.as_u64(), user_id.as_u64()))
            .collect::<BTreeSet<_>>()
            .into_iter()
            .collect();
        let list = paired(&asked);
        for row in reader.rows(MEMBERS, &list).await? {
            let pair = place(&asked, &row)?;
            if let Some(found) = member(&row).transpose() {
                self.members.insert(pair, found);
            }
        }
        for row in reader.rows(ROLES, &list).await? {
            if let Some(Ok(found)) = self.members.get_mut(&place(&asked, &row)?) {
                found.roles = roles_held(&row);
            }
        }
        Ok(())
    }

    fn targets(&self, wanted: &Wanted) -> BTreeMap<u64, BTreeSet<i64>> {
        let mut targets: BTreeMap<u64, BTreeSet<i64>> = BTreeMap::new();
        for (guild_id, channel_id, user_id) in &wanted.rooms {
            let (guild, user) = (guild_id.as_u64(), user_id.as_u64());
            let Some(Ok(room)) = self.rooms.get(channel_id) else {
                continue;
            };
            let Some(Ok(member)) = self.members.get(&(guild, user)) else {
                continue;
            };
            for layer in [Some(channel_id.as_u64()), room.parent]
                .into_iter()
                .flatten()
            {
                let useful = targets.entry(layer).or_default();
                useful.extend([signed(guild), signed(user)]);
                if let Ok(roles) = &member.roles {
                    useful.extend(roles.iter().map(|(role, _)| signed(*role)));
                }
            }
        }
        targets
    }

    async fn read_overwrites(
        &mut self,
        reader: &mut Reader<'_>,
        wanted: &Wanted,
    ) -> sqlx::Result<()> {
        let asked: serde_json::Map<String, serde_json::Value> = self
            .targets(wanted)
            .into_iter()
            .map(|(layer, targets)| {
                let targets: Vec<i64> = targets.into_iter().collect();
                (signed(layer).to_string(), targets.into())
            })
            .collect();
        let asked = serde_json::Value::from(asked).to_string();
        for row in reader.rows(OVERWRITES, &asked).await? {
            let key: String = row.try_get(0)?;
            let layer = number(&key).map_err(|_| {
                sqlx::Error::Protocol("a reading answered what nobody asked".into())
            })?;
            let list = |at| field::<Option<String>>(&row, at).map(Option::unwrap_or_default);
            let decoded: Read<Vec<_>> = list(1).and_then(|found| {
                let found = format!("{found};{}", list(2)?);
                let segments = found.split(';').filter(|segment| !segment.is_empty());
                segments.map(|segment| overwrite(layer, segment)).collect()
            });
            match decoded {
                Ok(decoded) if field::<bool>(&row, 3) == Ok(false) => {
                    let keyed = decoded
                        .into_iter()
                        .map(|(target, entry)| ((layer, target), entry));
                    self.overwrites.extend(keyed);
                }
                _ => {
                    self.unreadable_overwrites.insert(layer);
                }
            }
        }
        Ok(())
    }

    async fn read_speakers(
        &mut self,
        reader: &mut Reader<'_>,
        wanted: &Wanted,
    ) -> sqlx::Result<()> {
        let asked: Vec<Pair> = wanted
            .rooms
            .iter()
            .filter(|(_, channel_id, _)| {
                matches!(self.rooms.get(channel_id), Some(Ok(room)) if room.kind == ChannelType::Stage)
            })
            .map(|(_, channel_id, user_id)| (channel_id.as_u64(), user_id.as_u64()))
            .collect();
        for row in reader.rows(SPEAKERS, &paired(&asked)).await? {
            let speaks = match (field::<bool>(&row, 1), field::<bool>(&row, 2)) {
                (Ok(true), _) => Ok(true),
                (Ok(false), Ok(false)) => Ok(false),
                _ => Err(Damaged),
            };
            self.speakers.insert(place(&asked, &row)?, speaks);
        }
        Ok(())
    }

    async fn read_calls(&mut self, reader: &mut Reader<'_>, wanted: &Wanted) -> sqlx::Result<()> {
        let asked: Vec<ChannelId> = wanted.calls.iter().copied().collect();
        let list = listed(asked.iter().map(|dm_id| dm_id.as_u64()));
        for row in reader.rows(CALLS, &list).await? {
            if field::<i64>(&row, 0) == Ok(-1) {
                self.strays.extend(id(&row, 4));
                continue;
            }
            let dm_id = place(&asked, &row)?;
            let entry = self
                .calls
                .entry(dm_id)
                .or_insert_with(|| Ok(Call::default()));
            let Ok(call) = entry else { continue };
            let taken = (|| {
                call.group = field(&row, 1)?;
                call.saved_notes = field(&row, 2)?;
                call.encrypted = field(&row, 3)?;
                call.sealed = field(&row, 7)?;
                if field::<Option<i64>>(&row, 6)?.is_some() {
                    call.recipients.push(UserId::from_u64(id(&row, 4)?));
                    call.with_system |= field::<bool>(&row, 5)?;
                }
                Ok(())
            })();
            if let Err(damaged) = taken {
                *entry = Err(damaged);
            }
        }
        for row in reader.rows(BLOCKS, &list).await? {
            let Some(entry) = self.calls.get_mut(&place(&asked, &row)?) else {
                continue;
            };
            let Ok(call) = entry else { continue };
            let found: Read<(u64, u64, String)> =
                (|| Ok((id(&row, 1)?, id(&row, 2)?, field(&row, 3)?)))();
            match found {
                Ok((blocker, blocked, kind)) if kind == "blocked" => {
                    call.blocked.insert((blocker, blocked));
                }
                Ok((_, _, kind)) if ["pending_out", "pending_in", "friend"].contains(&&*kind) => {}
                _ => *entry = Err(Damaged),
            }
        }
        Ok(())
    }

    pub fn session(&self, session: SessionId, user_id: UserId, now: i64) -> Read<bool> {
        self.known(Part::Sessions)?;
        match self.sessions.get(&session) {
            Some(Ok(holder)) => Ok(holder.user_id == user_id
                && !holder.revoked
                && holder.expires_at > now
                && !holder.closed),
            Some(Err(damaged)) => Err(*damaged),
            None => Ok(false),
        }
    }

    pub fn bot(&self, token_hash: &str) -> Read<Option<UserId>> {
        self.known(Part::Bots)?;
        self.bots.get(token_hash).copied().unwrap_or(Ok(None))
    }

    pub fn room(&self, channel_id: ChannelId) -> Read<Option<Room>> {
        self.known(Part::Rooms)?;
        self.rooms.get(&channel_id).copied().transpose()
    }

    pub fn member(&self, guild_id: GuildId, user_id: UserId) -> Read<Option<&Member>> {
        self.known(Part::Rooms)?;
        match self.members.get(&(guild_id.as_u64(), user_id.as_u64())) {
            Some(Ok(member)) => Ok(Some(member)),
            Some(Err(damaged)) => Err(*damaged),
            None => Ok(None),
        }
    }

    pub fn speaks(&self, channel_id: ChannelId, user_id: UserId) -> Read<bool> {
        self.speakers
            .get(&(channel_id.as_u64(), user_id.as_u64()))
            .copied()
            .unwrap_or(Err(Damaged))
    }

    pub fn any_astray(&self) -> bool {
        !self.strays.is_empty()
    }

    pub fn astray(&self, user_id: UserId) -> bool {
        self.strays.contains(&user_id.as_u64())
    }

    pub fn call(&self, dm_id: ChannelId) -> Read<Option<&Call>> {
        self.known(Part::Calls)?;
        match self.calls.get(&dm_id) {
            Some(Ok(call)) => Ok(Some(call)),
            Some(Err(damaged)) => Err(*damaged),
            None => Ok(None),
        }
    }

    fn layer(&self, layer: u64, targets: &[u64]) -> Read<Vec<ChannelOverwrite>> {
        if self.unreadable_overwrites.contains(&layer) {
            return Err(Damaged);
        }
        targets
            .iter()
            .filter_map(|target| self.overwrites.get(&(layer, *target)).copied())
            .collect()
    }

    pub fn permissions(
        &self,
        channel_id: ChannelId,
        room: &Room,
        member: &Member,
        user_id: UserId,
    ) -> Read<Permissions> {
        let guild = room.guild_id.as_u64();
        let roles = member.roles.as_ref().map_err(|damaged| *damaged)?;
        let held = roles
            .iter()
            .fold(room.everyone?, |held, (_, bits)| held | bits);
        let owner = room.owner?.ok_or(Damaged)? == user_id.as_u64();
        let nsfw = room.nsfw?;
        let access = MemberAccess {
            guild_id: room.guild_id,
            user_id,
            base: if owner {
                Permissions::ADMINISTRATOR
            } else {
                Permissions::from_bits_truncate(held)
            },
            role_ids: roles
                .iter()
                .map(|(role, _)| RoleId::from_u64(*role))
                .collect(),
            standing: match nsfw {
                true => member.standing?,
                false => Standing::Cleared,
            },
        };
        let mut targets = vec![guild, user_id.as_u64()];
        targets.extend(roles.iter().map(|(role, _)| *role));
        targets.sort_unstable();
        targets.dedup();
        let own = self.layer(channel_id.as_u64(), &targets)?;
        let inherited = match room.parent {
            Some(parent) => self.layer(parent, &targets)?,
            None => Vec::new(),
        };
        let layered = layered_overwrites(channel_id, &inherited, &own);
        Ok(effective_permissions(&access, nsfw, &layered))
    }
}
