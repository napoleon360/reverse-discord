use super::automod::{self, InsertOutcome};
use super::j61a_tests::{opened, scratch, up_to};
use super::{instance, summaries, users};
use crate::Db;
use rcord_proto::automod::{
    AutomodAction, AutomodAlert, AutomodRule, AutomodTrigger, AutomodTriggerMetadata,
    AUTOMOD_AI_RULES_MAX,
};
use rcord_proto::ids::{ChannelId, GuildId, MessageId, Snowflake, UserId};
use rcord_proto::instance_ai::InstanceAiSettings;
use sqlx::SqlitePool;

const GUILD: GuildId = GuildId::from_u64(10);
const GENERAL: ChannelId = ChannelId::from_u64(20);
const NOW: i64 = 1_800_000_000;

async fn run(pool: &SqlitePool, sql: &str) {
    sqlx::raw_sql(sql).execute(pool).await.expect(sql);
}

async fn seeded() -> Db {
    let db = Db::connect("sqlite::memory:").await.expect("database");
    users::insert(&db.pool, UserId::from_u64(1), "alice", "hash")
        .await
        .expect("user");
    run(
        &db.pool,
        "INSERT INTO guilds (id, name, owner_id) VALUES (10, 'Atelier', 1), (11, 'Autre', 1);
         INSERT INTO channels (id, guild_id, name, kind, position) VALUES (20, 10, 'general', 'text', 0);
         INSERT INTO messages (id, channel_id, author_id, content) VALUES (900, 20, 1, 'extrait'), (901, 20, 1, 'extrait');",
    )
    .await;
    db
}

fn policy(id: u64, guild_id: GuildId) -> AutomodRule {
    AutomodRule {
        id: Snowflake::from_u64(id),
        guild_id,
        name: format!("Consigne {id}"),
        enabled: false,
        trigger_type: AutomodTrigger::AiPolicy,
        trigger_metadata: AutomodTriggerMetadata {
            policy: Some("Détecter les arnaques".into()),
            min_confidence: Some(85),
            ..AutomodTriggerMetadata::default()
        },
        actions: vec![
            AutomodAction::DeleteMessage,
            AutomodAction::SendAlert {
                channel_id: GENERAL,
            },
        ],
        exempt_role_ids: Vec::new(),
        exempt_channel_ids: Vec::new(),
        creator_id: Some(UserId::from_u64(1)),
        outside_ack: Some(4),
        created_at: NOW,
        updated_at: NOW,
    }
}

#[tokio::test]
async fn migration_0081_keeps_every_rule_and_alert_and_turns_no_ai_on() {
    let directory = scratch("migration-0081");
    let pool = opened(&directory.join("ancienne.db")).await;
    up_to(80).run(&pool).await.expect("0080");
    run(
        &pool,
        "INSERT INTO users (id, username, username_canonical, password_hash) VALUES (1, 'alice', 'alice', 'h');
         INSERT INTO guilds (id, name, owner_id) VALUES (10, 'Atelier', 1);
         INSERT INTO channels (id, guild_id, name, kind, position) VALUES (20, 10, 'general', 'text', 0);
         INSERT INTO messages (id, channel_id, author_id, content) VALUES (900, 20, 1, 'extrait');
         INSERT INTO automod_rules (id, guild_id, name, enabled, trigger_type, trigger_metadata_json, actions_json, exempt_roles_json, exempt_channels_json, creator_id, created_at, updated_at)
         VALUES (5, 10, 'Mots', 1, 'keyword', '{\"keywords\":[\"arnaque\"]}', '[{\"type\":\"block_message\"}]', '[\"7\"]', '[\"20\"]', 1, 11, 12);
         INSERT INTO automod_alerts (message_id, rule_id, rule_name, trigger_type, channel_id, matched, blocked, timeout_secs)
         VALUES (900, 5, 'Mots', 'keyword', 20, 'arnaque', 1, 60);
         INSERT INTO instance_settings (key, value) VALUES ('instance_ai_enabled', 'true'), ('instance_ai_endpoint', 'http://127.0.0.1:11434'), ('instance_ai_model', 'llama3.2');",
    )
    .await;
    up_to(81).run(&pool).await.expect("0081");
    let kept = automod::list(&pool, GUILD).await.expect("rules");
    assert_eq!(kept.len(), 1);
    let rule = &kept[0];
    assert_eq!(
        (rule.name.as_str(), rule.enabled, rule.trigger_type),
        ("Mots", true, AutomodTrigger::Keyword)
    );
    assert_eq!(rule.trigger_metadata.keywords, ["arnaque"]);
    assert_eq!(rule.actions, [AutomodAction::BlockMessage]);
    assert_eq!(rule.exempt_role_ids, [Snowflake::from_u64(7)]);
    assert_eq!(rule.exempt_channel_ids, [GENERAL]);
    assert_eq!(rule.creator_id, Some(UserId::from_u64(1)));
    assert_eq!((rule.created_at, rule.updated_at), (11, 12));
    assert_eq!(rule.outside_ack, None);
    let alerts = automod::alerts_for(&pool, &[MessageId::from_u64(900)])
        .await
        .expect("alerts");
    let alert = &alerts[&MessageId::from_u64(900)];
    assert_eq!(alert.matched.as_deref(), Some("arnaque"));
    assert!(alert.blocked && !alert.deleted && !alert.false_positive);
    assert_eq!((alert.confidence, alert.timeout_secs), (None, Some(60)));
    let settings = instance::ai_settings(&pool).await.expect("settings");
    assert!(settings.enabled, "the engine already in use stays in use");
    assert!(
        !settings.automod && !settings.external && !settings.external_confirmed,
        "an update never opens AutoMod by AI"
    );
    pool.close().await;
    let _ = std::fs::remove_dir_all(&directory);
}

#[tokio::test]
async fn a_guild_holds_three_ai_rules_and_a_stale_write_changes_nothing() {
    let db = seeded().await;
    let pool = &db.pool;
    for id in 1..=AUTOMOD_AI_RULES_MAX as u64 {
        assert_eq!(
            automod::insert(pool, &policy(id, GUILD))
                .await
                .expect("insert"),
            InsertOutcome::Created
        );
    }
    assert_eq!(
        automod::insert(pool, &policy(8, GUILD))
            .await
            .expect("ceiling"),
        InsertOutcome::AiLimitReached
    );
    let elsewhere = policy(9, GuildId::from_u64(11));
    assert_eq!(
        automod::insert(pool, &elsewhere).await.expect("other"),
        InsertOutcome::Created
    );
    let mut guilds = automod::guilds_asking_an_ai(pool).await.expect("guilds");
    guilds.sort();
    assert_eq!(guilds, [GUILD, GuildId::from_u64(11)]);
    let first = automod::get(pool, GUILD, Snowflake::from_u64(1))
        .await
        .expect("get")
        .expect("rule");
    assert_eq!(first, policy(1, GUILD), "every field comes back");
    let stopped = AutomodRule {
        updated_at: NOW + 1,
        outside_ack: None,
        ..first.clone()
    };
    assert!(automod::update(pool, &stopped, NOW).await.expect("stop"));
    let late = AutomodRule {
        enabled: true,
        updated_at: NOW + 2,
        ..first
    };
    assert!(
        !automod::update(pool, &late, NOW).await.expect("late"),
        "a page read before the stop cannot turn the rule back on"
    );
    assert_eq!(
        automod::get(pool, GUILD, Snowflake::from_u64(1))
            .await
            .expect("get"),
        Some(stopped)
    );
}

#[tokio::test]
async fn an_alert_keeps_what_the_ai_said_and_one_review() {
    let db = seeded().await;
    let pool = &db.pool;
    let alert = AutomodAlert {
        rule_id: Snowflake::from_u64(1),
        rule_name: "Consigne 1".into(),
        trigger_type: AutomodTrigger::AiPolicy,
        channel_id: GENERAL,
        matched: None,
        blocked: false,
        timeout_secs: None,
        deleted: true,
        confidence: Some(91),
        reason: Some("Promesse de gain".into()),
        message_id: Some(MessageId::from_u64(777)),
        false_positive: false,
    };
    let plain = AutomodAlert {
        trigger_type: AutomodTrigger::Keyword,
        ..alert.clone()
    };
    let (seen, other) = (MessageId::from_u64(900), MessageId::from_u64(901));
    let summed = || async {
        let read = summaries::pending(pool, GENERAL, 0, 10)
            .await
            .expect("source");
        read.into_iter()
            .map(|message| message.content)
            .collect::<Vec<_>>()
    };
    assert_eq!(summed().await, ["extrait", "extrait"]);
    automod::record_alert(pool, seen, &alert).await.expect("ai");
    automod::record_alert(pool, other, &plain)
        .await
        .expect("keyword");
    assert_eq!(
        summed().await,
        ["", ""],
        "the excerpt of an alert is never summed up"
    );
    let read = automod::alerts_for(pool, &[seen]).await.expect("read");
    assert_eq!(read[&seen], alert);
    assert!(automod::review_alert(pool, seen, true).await.expect("mark"));
    assert!(!automod::review_alert(pool, seen, true).await.expect("same"));
    assert!(!automod::review_alert(pool, other, true)
        .await
        .expect("not an AI alert"));
    let counted = automod::false_positives(pool, &[alert.rule_id])
        .await
        .expect("count");
    assert_eq!(counted.get(&alert.rule_id), Some(&1));
    assert!(automod::review_alert(pool, seen, false)
        .await
        .expect("undo"));
    assert!(automod::false_positives(pool, &[alert.rule_id])
        .await
        .expect("count")
        .is_empty());
}

#[tokio::test]
async fn two_crossed_instance_changes_never_undo_a_stop() {
    let db = seeded().await;
    let pool = &db.pool;
    let on = InstanceAiSettings {
        enabled: true,
        endpoint: Some("http://127.0.0.1:11434".into()),
        model: Some("llama3.2".into()),
        automod: true,
        external: true,
        external_confirmed: true,
        external_epoch: 3,
        ..InstanceAiSettings::default()
    };
    instance::save_ai_settings(pool, &on).await.expect("save");
    assert_eq!(instance::ai_settings(pool).await.expect("read"), on);
    let stopped = InstanceAiSettings {
        automod: false,
        ..on.clone()
    };
    let retuned = InstanceAiSettings {
        summary_window_minutes: 30,
        ..on.clone()
    };
    assert!(instance::change_ai_settings(pool, &on, &stopped)
        .await
        .expect("stop"));
    assert!(!instance::change_ai_settings(pool, &on, &retuned)
        .await
        .expect("late"));
    assert_eq!(instance::ai_settings(pool).await.expect("read"), stopped);
}
