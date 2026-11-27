use super::automations::{ensure_identity_with, Identity};
use super::{automations, automod, begin_immediate, channels, discovery, guilds, roles, stage};
use rcord_proto::automation::Automation;
use rcord_proto::automod::AutomodRule;
use rcord_proto::ids::GuildId;
use rcord_proto::rest::{Channel, ChannelType, Guild, Role};
use rcord_proto::ChannelOverwrite;
use sqlx::SqlitePool;

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct StagedChannel {
    pub channel: Channel,
    pub stage_topic: String,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct GuildSnapshot {
    pub guild: Guild,
    pub description: String,
    pub roles: Vec<Role>,
    pub channels: Vec<StagedChannel>,
    pub overwrites: Vec<ChannelOverwrite>,
    pub automod_rules: Vec<AutomodRule>,
    pub automations: Vec<Automation>,
}

pub async fn snapshot(pool: &SqlitePool, guild_id: GuildId) -> sqlx::Result<Option<GuildSnapshot>> {
    let Some(guild) = guilds::get(pool, guild_id).await? else {
        return Ok(None);
    };
    let description = discovery::settings(pool, guild_id)
        .await?
        .map(|settings| settings.description)
        .unwrap_or_default();
    let mut staged = Vec::new();
    for channel in channels::list_guild(pool, guild_id)
        .await?
        .into_iter()
        .filter(|channel| !channel.is_temporary())
    {
        let stage_topic = if channel.kind == ChannelType::Stage {
            stage::topic(pool, channel.id).await?.unwrap_or_default()
        } else {
            String::new()
        };
        staged.push(StagedChannel {
            channel,
            stage_topic,
        });
    }
    Ok(Some(GuildSnapshot {
        guild,
        description,
        roles: roles::list(pool, guild_id).await?,
        channels: staged,
        overwrites: roles::guild_overwrites(pool, guild_id).await?,
        automod_rules: automod::list(pool, guild_id).await?,
        automations: automations::list(pool, guild_id).await?,
    }))
}

pub struct Blueprint<'a> {
    pub guild: &'a Guild,
    pub description: &'a str,
    pub roles: &'a [Role],
    pub channels: &'a [StagedChannel],
    pub overwrites: &'a [ChannelOverwrite],
    pub automod_rules: &'a [AutomodRule],
    pub automations: &'a [Automation],
    pub identity: Identity<'a>,
}

pub async fn create(pool: &SqlitePool, blueprint: &Blueprint<'_>) -> sqlx::Result<()> {
    let guild = blueprint.guild;
    let mut tx = begin_immediate(pool).await?;
    sqlx::query(
        "INSERT INTO guilds (id, name, owner_id, icon_path, discover_description)
         VALUES (?, ?, ?, NULL, ?)",
    )
    .bind(guild.id.as_u64() as i64)
    .bind(&guild.name)
    .bind(guild.owner_id.as_u64() as i64)
    .bind(blueprint.description)
    .execute(&mut *tx)
    .await?;
    sqlx::query("INSERT INTO guild_members (guild_id, user_id) VALUES (?, ?)")
        .bind(guild.id.as_u64() as i64)
        .bind(guild.owner_id.as_u64() as i64)
        .execute(&mut *tx)
        .await?;
    for role in blueprint.roles {
        roles::insert_with(&mut *tx, role).await?;
    }
    for staged in blueprint.channels {
        channels::insert_kind_rows(&mut tx, &staged.channel, &staged.stage_topic).await?;
    }
    for overwrite in blueprint.overwrites {
        sqlx::query(
            "INSERT INTO channel_overwrites (channel_id, target_id, target_kind, allow_bits, deny_bits)
             VALUES (?, ?, ?, ?, ?)",
        )
        .bind(overwrite.channel_id.as_u64() as i64)
        .bind(overwrite.target_id.as_u64() as i64)
        .bind(overwrite.target_kind.as_str())
        .bind(overwrite.allow.bits() as i64)
        .bind(overwrite.deny.bits() as i64)
        .execute(&mut *tx)
        .await?;
    }
    for rule in blueprint.automod_rules {
        automod::insert_row(&mut tx, rule).await?;
    }
    if !blueprint.automations.is_empty() {
        ensure_identity_with(&mut tx, guild.id, blueprint.identity).await?;
        for automation in blueprint.automations {
            automations::insert_row(&mut tx, automation).await?;
        }
    }
    tx.commit().await
}
