use crate::e2e_j58_fix_a::{
    connect_as, decrypt, dispatch_where, id_of, offline, push_service, pushes_after, quiet_about,
    settled, spawn_server, spawn_server_with, subscribe_push, summary_room, Account, Inbox, Room,
    TestServer, PASSWORD,
};
use crate::e2e_j58_hs_b_chess_review::{
    engine, raw_id, scratch_log, spawn_server as spawn_chess, Account as Player,
    TestServer as ChessServer,
};
use p256::SecretKey;
use rcord_proto::ids::Snowflake;
use rcord_proto::Permissions;
use rcord_server::summaries::tick;
use reqwest::{Method, StatusCode};
use serde_json::{json, Value};
use std::time::Duration;

const DELETED_NAME: &str = "Utilisateur supprimé";
const ENGINE_MISSING: i64 = 40147;
const PGN_CAP: usize = 65_536;
const REPORT_CAP: usize = 1_048_576;

struct Listener {
    secret: SecretKey,
    auth: [u8; 16],
    inbox: Inbox,
    seen: usize,
}

impl Listener {
    async fn next_body(&mut self) -> Value {
        let pushes = pushes_after(&self.inbox, self.seen)
            .await
            .expect("a push notification");
        let payload = decrypt(&pushes[self.seen], &self.secret, &self.auth);
        self.seen += 1;
        payload
    }
}

async fn say_in(
    server: &TestServer,
    author: &Account,
    channel: impl std::fmt::Display,
    content: &str,
) {
    let (status, sent) = server
        .post(
            &format!("/channels/{channel}/messages"),
            author,
            json!({ "content": content }),
        )
        .await;
    assert_eq!(status, StatusCode::OK, "{sent}");
}

async fn channel_name(
    server: &TestServer,
    owner: &Account,
    guild: impl std::fmt::Display,
    channel: impl std::fmt::Display,
) -> String {
    let (status, listed) = server
        .get(&format!("/guilds/{guild}/channels"), owner)
        .await;
    assert_eq!(status, StatusCode::OK, "{listed}");
    let wanted = channel.to_string();
    listed
        .as_array()
        .expect("channels")
        .iter()
        .find(|entry| entry["id"].as_str() == Some(wanted.as_str()))
        .and_then(|entry| entry["name"].as_str())
        .expect("channel name")
        .to_string()
}

fn assert_plain(body: &str) {
    for mark in [
        "**", "__", "~~", "||", "`", "](", "<@", "<#", "<t:", "> ", "# ",
    ] {
        assert!(!body.contains(mark), "{mark:?} left in {body:?}");
    }
}

#[tokio::test]
async fn push_bodies_are_readable_text_and_never_reveal_a_spoiler() {
    let (inbox, address) = push_service().await;
    let server = spawn_server_with("pushtext", Some(address)).await;
    let alice = server.register("alice_pushtext").await;
    let bob = server.register("bob_pushtext").await;
    let room = server.room(&alice, "Atelier", &[&bob]).await;
    let general = channel_name(&server, &alice, room.guild, room.general).await;
    let hidden = server.text_channel(&alice, room.guild, "coulisses").await;
    let (status, denied) = server
        .call(
            Method::PUT,
            &format!("/channels/{hidden}/overwrites/{}", room.guild),
            &alice,
            Some(json!({ "target_kind": "role", "deny": Permissions::VIEW_CHANNEL.bits() })),
        )
        .await;
    assert_eq!(status, StatusCode::OK, "{denied}");
    let (status, role) = server
        .post(
            &format!("/guilds/{}/roles", room.guild),
            &alice,
            json!({ "name": "Veilleurs", "permissions": 0, "position": 1, "mentionable": true }),
        )
        .await;
    assert_eq!(status, StatusCode::OK, "{role}");
    let role = id_of(&role["id"]);
    let (status, saved) = server
        .patch(
            "/users/@me/settings",
            &bob,
            json!({ "notifications": [{ "scope": "guild", "scope_id": room.guild.to_string(), "level": "all" }] }),
        )
        .await;
    assert_eq!(status, StatusCode::OK, "{saved}");
    let (secret, auth) = subscribe_push(&server, &bob, "bob").await;
    offline(bob.id).await;
    let mut phone = Listener {
        secret,
        auth,
        inbox,
        seen: 0,
    };

    let cases: Vec<(String, String)> = vec![
        (
            "**Gras** puis *italique*".into(),
            "Gras puis italique".into(),
        ),
        (
            "__souligné__ et ~~barré~~".into(),
            "souligné et barré".into(),
        ),
        ("# Grand titre".into(), "Grand titre".into()),
        ("-# Petite note".into(), "Petite note".into()),
        (
            "> une citation\n> sur deux lignes".into(),
            "une citation sur deux lignes".into(),
        ),
        ("`let x = 1;` en ligne".into(), "let x = 1; en ligne".into()),
        ("```rust\nfn main() {}\n```".into(), "fn main() {}".into()),
        (
            "[la fiche](https://exemple.fr/fiche) à lire".into(),
            "la fiche à lire".into(),
        ),
        (
            "***~~__tout à la fois__~~***".into(),
            "tout à la fois".into(),
        ),
        (
            "\\*pas en italique\\* et \\<@1>".into(),
            "*pas en italique* et <@1>".into(),
        ),
        ("`**gardé tel quel**`".into(), "**gardé tel quel**".into()),
        (
            format!(
                "Bonjour <@{}> et <@&{role}>, voir <#{}> et <#{hidden}>",
                alice.id, room.general
            ),
            format!(
                "Bonjour @alice_pushtext et @Veilleurs, voir #{general} et #salon inaccessible"
            ),
        ),
    ];
    for (content, expected) in &cases {
        say_in(&server, &alice, room.general, content).await;
        let payload = phone.next_body().await;
        let body = payload["body"].as_str().expect("body");
        assert_eq!(body, expected, "{content:?}");
    }
    assert!(!cases
        .last()
        .map(|case| case.1.contains("coulisses"))
        .unwrap_or(true));

    say_in(
        &server,
        &alice,
        room.general,
        "Fin : ||le majordome est coupable|| !",
    )
    .await;
    let first = phone.next_body().await;
    say_in(&server, &alice, room.general, "Fin : ||Rose|| !").await;
    let second = phone.next_body().await;
    for payload in [&first, &second] {
        let text = payload.to_string();
        assert!(
            !text.contains("majordome") && !text.contains("Rose"),
            "{text}"
        );
        assert_plain(payload["body"].as_str().expect("body"));
    }
    assert_eq!(
        first["body"], second["body"],
        "the veil never reveals how long the hidden text is"
    );
    for content in [
        "`||` puis ||le trésor est sous le chêne||",
        "**||le trésor est sous le chêne||**",
        "||**le trésor** est sous le chêne||",
        "||<@1> le trésor est sous le chêne||",
    ] {
        say_in(&server, &alice, room.general, content).await;
        let payload = phone.next_body().await;
        assert!(
            !payload.to_string().contains("trésor"),
            "{content}: {payload}"
        );
    }

    let long = format!("{}||{}||", "a".repeat(170), "secret ".repeat(20));
    say_in(&server, &alice, room.general, &long).await;
    let payload = phone.next_body().await;
    assert!(!payload.to_string().contains("secret"), "{payload}");

    let (status, dm) = server
        .post(
            "/dms",
            &alice,
            json!({ "recipient_ids": [bob.id.to_string()] }),
        )
        .await;
    assert_eq!(status, StatusCode::OK, "{dm}");
    let dm = id_of(&dm["id"]);
    let (status, sent) = server
        .post(
            &format!("/dms/{dm}/messages"),
            &alice,
            json!({ "content": "**Psst** ||le code est 4512||" }),
        )
        .await;
    assert_eq!(status, StatusCode::OK, "{sent}");
    let payload = phone.next_body().await;
    assert!(!payload.to_string().contains("4512"), "{payload}");
    assert!(
        payload["body"].as_str().expect("body").starts_with("Psst "),
        "{payload}"
    );
    server.cleanup().await;
}

async fn covered_messages(
    server: &TestServer,
    account: &Account,
    channel: impl std::fmt::Display,
) -> Vec<Value> {
    let (status, history) = server
        .get(&format!("/channels/{channel}/messages?limit=20"), account)
        .await;
    assert_eq!(status, StatusCode::OK, "{history}");
    history.as_array().cloned().expect("history")
}

async fn hears_summaries_of(
    socket: &mut crate::common::GatewaySocket,
    channel: impl std::fmt::Display,
) -> bool {
    let wanted = channel.to_string();
    tokio::time::timeout(
        Duration::from_secs(8),
        dispatch_where(socket, "CHANNEL_SUMMARIES_UPDATE", |data| {
            data["channel_id"].as_str() == Some(wanted.as_str())
        }),
    )
    .await
    .ok()
    .flatten()
    .is_some()
}

async fn summarised_room(
    label: &str,
) -> (
    TestServer,
    Account,
    Account,
    Room,
    crate::common::GatewaySocket,
) {
    let (server, _ai, alice, bob, room, _) = summary_room(label).await;
    server.burst(&[&alice, &bob], room.general, "lac").await;
    assert_eq!(tick(&server.state, settled()).await.stored, 1);
    assert_eq!(server.topics(&alice, room.general).await.len(), 1);
    let watcher = connect_as(&server, &alice).await;
    (server, alice, bob, room, watcher)
}

async fn summarised(
    label: &str,
) -> (
    TestServer,
    Account,
    Account,
    Snowflake,
    crate::common::GatewaySocket,
) {
    let (server, alice, bob, room, watcher) = summarised_room(label).await;
    (server, alice, bob, room.general, watcher)
}

struct Robot {
    authorization: String,
}

async fn robot(server: &TestServer, owner: &Account, guild: Snowflake) -> Robot {
    let (status, created) = server
        .post(
            "/applications",
            owner,
            json!({ "name": "Rangement", "description": "Robot de rangement du salon" }),
        )
        .await;
    assert_eq!(status, StatusCode::OK, "{created}");
    let token = created["token"].as_str().expect("bot token").to_string();
    let application = id_of(&created["application"]["id"]);
    let granted =
        Permissions::VIEW_CHANNEL | Permissions::SEND_MESSAGES | Permissions::MANAGE_MESSAGES;
    let (status, installed) = server
        .post(
            &format!("/applications/{application}/install"),
            owner,
            json!({ "guild_id": guild.to_string(), "permissions": granted.bits() }),
        )
        .await;
    assert_eq!(status, StatusCode::OK, "{installed}");
    Robot {
        authorization: format!("Bot {token}"),
    }
}

async fn as_robot(
    server: &TestServer,
    robot: &Robot,
    method: Method,
    path: &str,
    body: Value,
) -> (StatusCode, Value) {
    let response = reqwest::Client::new()
        .request(method, server.url(path))
        .header(reqwest::header::AUTHORIZATION, &robot.authorization)
        .json(&body)
        .send()
        .await
        .expect("robot request");
    let status = response.status();
    let text = response.text().await.expect("robot body");
    (
        status,
        serde_json::from_str(&text).unwrap_or(Value::String(text)),
    )
}

fn covers(topic: &Value, message: Snowflake) -> bool {
    id_of(&topic["first_message_id"]).as_u64() <= message.as_u64()
        && message.as_u64() <= id_of(&topic["last_message_id"]).as_u64()
}

async fn summary_rows(server: &TestServer, column: &str, id: Snowflake) -> i64 {
    sqlx::query_as::<_, (i64,)>(&format!(
        "SELECT COUNT(*) FROM channel_summaries WHERE {column} = ?"
    ))
    .bind(raw_id(id))
    .fetch_one(&server.state.db.pool)
    .await
    .expect("summary rows")
    .0
}

#[tokio::test]
async fn a_deleted_covered_message_announces_the_stale_summary() {
    let (server, alice, _bob, channel, mut watcher) = summarised("fixcdel").await;
    let removed = id_of(&covered_messages(&server, &alice, channel).await[0]["id"]);
    let (status, _) = server
        .delete(&format!("/channels/{channel}/messages/{removed}"), &alice)
        .await;
    assert!(status.is_success(), "{status}");
    assert!(
        hears_summaries_of(&mut watcher, channel).await,
        "a deleted covered message announces the stale topic"
    );
    assert!(server.topics(&alice, channel).await.is_empty());
    server.cleanup().await;
}

#[tokio::test]
async fn an_edited_covered_message_announces_the_stale_summary() {
    let (server, alice, _bob, channel, mut watcher) = summarised("fixcedit").await;
    let edited = covered_messages(&server, &alice, channel)
        .await
        .iter()
        .find(|message| message["author_id"] == json!(alice.id.to_string()))
        .map(|message| id_of(&message["id"]))
        .expect("a message of alice");
    let (status, _) = server
        .patch(
            &format!("/channels/{channel}/messages/{edited}"),
            &alice,
            json!({ "content": "Finalement ce sera dimanche" }),
        )
        .await;
    assert_eq!(status, StatusCode::OK);
    assert!(
        hears_summaries_of(&mut watcher, channel).await,
        "an edited covered message announces the stale topic"
    );
    assert!(server.topics(&alice, channel).await.is_empty());
    server.cleanup().await;
}

#[tokio::test]
async fn a_bulk_delete_announces_the_stale_summary() {
    let (server, alice, _bob, channel, mut watcher) = summarised("fixcbulk").await;
    let batch: Vec<String> = covered_messages(&server, &alice, channel)
        .await
        .iter()
        .take(2)
        .map(|message| message["id"].as_str().expect("id").to_string())
        .collect();
    let (status, bulk) = server
        .post(
            &format!("/channels/{channel}/messages/bulk-delete"),
            &alice,
            json!({ "messages": batch }),
        )
        .await;
    assert!(status.is_success(), "{status} {bulk}");
    assert!(
        hears_summaries_of(&mut watcher, channel).await,
        "a bulk delete announces the stale topic"
    );
    assert!(server.topics(&alice, channel).await.is_empty());
    server.cleanup().await;
}

#[tokio::test]
async fn an_account_deletion_announces_the_summaries_that_quoted_it() {
    let (server, alice, bob, channel, mut watcher) = summarised("fixcgone").await;
    let (status, gone) = server
        .call(
            Method::DELETE,
            "/users/@me",
            &bob,
            Some(json!({ "password": PASSWORD })),
        )
        .await;
    assert_eq!(status, StatusCode::OK, "{gone}");
    assert!(
        hears_summaries_of(&mut watcher, channel).await,
        "an account deletion announces the topics that quoted it"
    );
    assert!(server.topics(&alice, channel).await.is_empty());
    server.cleanup().await;
}

fn unix_now() -> i64 {
    i64::try_from(
        std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .expect("clock")
            .as_secs(),
    )
    .expect("seconds")
}

#[tokio::test]
async fn an_expired_covered_message_announces_the_stale_summary() {
    let (server, alice, _bob, channel, mut watcher) = summarised("fixcexpire").await;
    let expiring = id_of(&covered_messages(&server, &alice, channel).await[0]["id"]);
    sqlx::query("UPDATE messages SET expires_at = 1 WHERE id = ?")
        .bind(raw_id(expiring))
        .execute(&server.state.db.pool)
        .await
        .expect("an expiring message");
    let vanished = rcord_server::timers::sweep_ephemeral(&server.state, unix_now())
        .await
        .expect("sweep");
    assert_eq!(vanished, 1);
    assert!(
        hears_summaries_of(&mut watcher, channel).await,
        "an expired covered message announces the stale topic"
    );
    assert!(server.topics(&alice, channel).await.is_empty());
    server.cleanup().await;
}

#[tokio::test]
async fn a_covered_message_removed_by_retention_announces_the_stale_summary() {
    let (server, alice, _bob, channel, mut watcher) = summarised("fixcretain").await;
    let pool = &server.state.db.pool;
    let old = id_of(&covered_messages(&server, &alice, channel).await[0]["id"]);
    sqlx::query("UPDATE messages SET created_at = datetime('now', '-40 days') WHERE id = ?")
        .bind(raw_id(old))
        .execute(pool)
        .await
        .expect("an old message");
    sqlx::query(
        "INSERT OR REPLACE INTO instance_settings (key, value) VALUES ('message_retention_days', '30')",
    )
    .execute(pool)
    .await
    .expect("retention");
    let report = rcord_server::maintenance::purge_and_announce(&server.state)
        .await
        .expect("purge");
    assert_eq!(report.expired_messages, 1);
    assert!(
        hears_summaries_of(&mut watcher, channel).await,
        "a covered message removed by retention announces the stale topic"
    );
    assert!(server.topics(&alice, channel).await.is_empty());
    server.cleanup().await;
}

async fn hears_event(
    socket: &mut crate::common::GatewaySocket,
    event: &str,
    id: impl std::fmt::Display,
) -> bool {
    let wanted = id.to_string();
    tokio::time::timeout(
        Duration::from_secs(8),
        dispatch_where(socket, event, |data| {
            data["id"].as_str() == Some(wanted.as_str())
        }),
    )
    .await
    .ok()
    .flatten()
    .is_some()
}

#[tokio::test]
async fn a_moderator_deleting_a_covered_message_announces_the_stale_summary() {
    let (server, alice, bob, channel, mut watcher) = summarised("fixcmoddel").await;
    let removed = covered_messages(&server, &alice, channel)
        .await
        .iter()
        .find(|message| message["author_id"] == json!(bob.id.to_string()))
        .map(|message| id_of(&message["id"]))
        .expect("a message of bob");
    let (status, _) = server
        .delete(&format!("/channels/{channel}/messages/{removed}"), &alice)
        .await;
    assert!(status.is_success(), "{status}");
    assert!(
        hears_summaries_of(&mut watcher, channel).await,
        "a covered message removed by a moderator announces the stale topic"
    );
    assert!(server.topics(&alice, channel).await.is_empty());
    server.cleanup().await;
}

#[tokio::test]
async fn a_ban_that_purges_covered_messages_announces_the_stale_summary() {
    let (server, alice, bob, room, mut watcher) = summarised_room("fixcban").await;
    let (status, banned) = server
        .call(
            Method::PUT,
            &format!("/guilds/{}/bans/{}", room.guild, bob.id),
            &alice,
            Some(json!({ "delete_message_seconds": 3_600 })),
        )
        .await;
    assert!(status.is_success(), "{status} {banned}");
    assert!(
        hears_summaries_of(&mut watcher, room.general).await,
        "a ban that purges covered messages announces the stale topic"
    );
    assert!(server.topics(&alice, room.general).await.is_empty());
    server.cleanup().await;
}

#[tokio::test]
async fn a_robot_purge_announces_the_stale_summary() {
    let (server, alice, _bob, room, mut watcher) = summarised_room("fixcrobot").await;
    let cleaner = robot(&server, &alice, room.guild).await;
    let batch: Vec<String> = covered_messages(&server, &alice, room.general)
        .await
        .iter()
        .take(3)
        .map(|message| message["id"].as_str().expect("id").to_string())
        .collect();
    let (status, purged) = as_robot(
        &server,
        &cleaner,
        Method::POST,
        &format!("/channels/{}/messages/bulk-delete", room.general),
        json!({ "messages": batch }),
    )
    .await;
    assert!(status.is_success(), "{status} {purged}");
    assert!(
        hears_summaries_of(&mut watcher, room.general).await,
        "a robot purge announces the stale topic"
    );
    assert!(server.topics(&alice, room.general).await.is_empty());
    server.cleanup().await;
}

#[tokio::test]
async fn an_application_edit_of_a_covered_message_announces_the_stale_summary() {
    let (server, _ai, alice, bob, room, _) = summary_room("fixcappedit").await;
    let helper = robot(&server, &alice, room.guild).await;
    for index in 0..6 {
        let author = if index % 2 == 0 { &alice } else { &bob };
        say_in(
            &server,
            author,
            room.general,
            &format!("On part au lac samedi, détail {index}"),
        )
        .await;
    }
    let (status, posted) = as_robot(
        &server,
        &helper,
        Method::POST,
        &format!("/channels/{}/messages", room.general),
        json!({ "content": "Covoiturage : trois places", "embeds": [{ "title": "Places libres" }] }),
    )
    .await;
    assert_eq!(status, StatusCode::OK, "{posted}");
    let covered = id_of(&posted["id"]);
    server.burst(&[&alice, &bob], room.general, "lac").await;
    assert!(tick(&server.state, settled()).await.stored >= 1);
    assert!(server
        .topics(&alice, room.general)
        .await
        .iter()
        .any(|topic| covers(topic, covered)));
    let mut watcher = connect_as(&server, &alice).await;
    let (status, edited) = as_robot(
        &server,
        &helper,
        Method::PATCH,
        &format!("/channels/{}/messages/{covered}", room.general),
        json!({ "content": "Covoiturage : complet", "embeds": [{ "title": "Plus de place" }] }),
    )
    .await;
    assert_eq!(status, StatusCode::OK, "{edited}");
    assert!(
        hears_summaries_of(&mut watcher, room.general).await,
        "an application edit of a covered message announces the stale topic"
    );
    assert!(!server
        .topics(&alice, room.general)
        .await
        .iter()
        .any(|topic| covers(topic, covered)));
    server.cleanup().await;
}

#[tokio::test]
async fn deleting_the_summarised_channel_takes_its_topics_away_with_it() {
    let (server, alice, _bob, room, mut watcher) = summarised_room("fixcdropchannel").await;
    let (status, removed) = server
        .delete(&format!("/channels/{}", room.general), &alice)
        .await;
    assert!(status.is_success(), "{status} {removed}");
    assert!(
        hears_event(&mut watcher, "CHANNEL_DELETE", room.general).await,
        "open clients drop the channel, its drawer and its banner"
    );
    assert_eq!(summary_rows(&server, "channel_id", room.general).await, 0);
    server.cleanup().await;
}

#[tokio::test]
async fn deleting_the_server_takes_its_topics_away_with_it() {
    let (server, alice, _bob, room, mut watcher) = summarised_room("fixcdropguild").await;
    let (status, removed) = server
        .delete(&format!("/guilds/{}", room.guild), &alice)
        .await;
    assert!(status.is_success(), "{status} {removed}");
    assert!(
        hears_event(&mut watcher, "GUILD_DELETE", room.guild).await,
        "open clients drop the server, its drawers and its banners"
    );
    assert_eq!(summary_rows(&server, "guild_id", room.guild).await, 0);
    server.cleanup().await;
}

#[tokio::test]
async fn turning_server_summaries_off_announces_every_cleared_channel() {
    let (server, alice, _bob, room, mut watcher) = summarised_room("fixcswitchoff").await;
    let (status, switched) = server
        .patch(
            &format!("/guilds/{}/summaries", room.guild),
            &alice,
            json!({ "enabled": false }),
        )
        .await;
    assert_eq!(status, StatusCode::OK, "{switched}");
    assert!(
        hears_summaries_of(&mut watcher, room.general).await,
        "an open drawer hears that its topics were cleared"
    );
    assert_eq!(summary_rows(&server, "guild_id", room.guild).await, 0);
    assert!(server.topics(&alice, room.general).await.is_empty());
    server.cleanup().await;
}

async fn instance_admin(server: &TestServer, account: &Account, username: &str) {
    rcord_db::repos::instance::set_admin_by_username(&server.state.db.pool, username, true)
        .await
        .expect("promotion");
    let (status, setup) = server
        .post("/auth/totp/setup", account, json!({ "password": PASSWORD }))
        .await;
    assert_eq!(status, StatusCode::OK, "{setup}");
    let secret = setup["secret"].as_str().expect("totp secret");
    let (status, enabled) = server
        .post(
            "/auth/totp/enable",
            account,
            json!({ "code": crate::common::current_code(secret) }),
        )
        .await;
    assert_eq!(status, StatusCode::OK, "{enabled}");
    let (status, sudo) = server
        .post("/auth/sudo", account, json!({ "password": PASSWORD }))
        .await;
    assert_eq!(status, StatusCode::OK, "{sudo}");
}

#[tokio::test]
async fn turning_the_instance_ai_off_and_on_announces_every_summarised_channel() {
    let (server, alice, bob, room, mut watcher) = summarised_room("fixcinstanceoff").await;
    instance_admin(&server, &alice, "alice_fixcinstanceoff").await;
    let (status, saved) = server
        .patch("/admin/instance-ai", &alice, json!({ "enabled": false }))
        .await;
    assert_eq!(status, StatusCode::OK, "{saved}");
    assert!(
        hears_summaries_of(&mut watcher, room.general).await,
        "an open drawer hears that the instance AI went away"
    );
    assert!(server.topics(&bob, room.general).await.is_empty());
    let (status, saved) = server
        .patch("/admin/instance-ai", &alice, json!({ "enabled": true }))
        .await;
    assert_eq!(status, StatusCode::OK, "{saved}");
    assert!(
        hears_summaries_of(&mut watcher, room.general).await,
        "the topics come back when the instance AI returns"
    );
    assert_eq!(server.topics(&bob, room.general).await.len(), 1);
    server.cleanup().await;
}

#[tokio::test]
async fn a_withdrawn_summary_is_announced_to_open_clients() {
    let (server, _ai, alice, bob, room, _) = summary_room("fixcwithdraw").await;
    server.burst(&[&alice, &bob], room.general, "retrait").await;
    assert_eq!(tick(&server.state, settled()).await.stored, 1);
    let topic = server.topics(&alice, room.general).await;
    let summary = id_of(&topic[0]["id"]);
    let mut watcher = connect_as(&server, &bob).await;
    let (status, _) = server
        .delete(
            &format!("/channels/{}/summaries/{summary}", room.general),
            &alice,
        )
        .await;
    assert!(status.is_success(), "{status}");
    assert!(hears_summaries_of(&mut watcher, room.general).await);
    assert!(server.topics(&bob, room.general).await.is_empty());
    server.cleanup().await;
}

async fn befriend(server: &TestServer, left: &Account, right: &Account) {
    let (status, body) = server
        .post("/friends", left, json!({ "user_id": right.id }))
        .await;
    assert_eq!(status, StatusCode::OK, "friend request: {body}");
    let (status, body) = server
        .call(
            Method::PUT,
            &format!("/friends/{}", left.id),
            right,
            Some(json!({})),
        )
        .await;
    assert_eq!(status, StatusCode::OK, "friend accept: {body}");
}

fn group_of(members: &[&Account]) -> Value {
    json!({ "recipient_ids": members.iter().map(|member| member.id.to_string()).collect::<Vec<_>>() })
}

#[tokio::test]
async fn a_departure_notice_renamed_by_an_account_deletion_reaches_open_sessions() {
    let server = spawn_server("fixcnotice").await;
    let alice = server.register("alice_fixc_notice").await;
    let bob = server.register("bob_fixc_notice").await;
    let carol = server.register("carol_fixc_notice").await;
    befriend(&server, &alice, &bob).await;
    befriend(&server, &alice, &carol).await;
    let (status, group) = server.post("/dms", &alice, group_of(&[&bob, &carol])).await;
    assert_eq!(status, StatusCode::OK, "{group}");
    let group = id_of(&group["id"]);
    let (status, left) = server
        .post(
            "/users/@me/groups/leave",
            &bob,
            json!({ "group_ids": [group.to_string()], "silent": false }),
        )
        .await;
    assert_eq!(status, StatusCode::OK, "{left}");
    let (status, history) = server
        .get(&format!("/dms/{group}/messages?limit=10"), &carol)
        .await;
    assert_eq!(status, StatusCode::OK, "{history}");
    let notice = history
        .as_array()
        .expect("history")
        .iter()
        .find(|message| message["group_event"] == "leave")
        .cloned()
        .expect("a departure notice");
    assert_eq!(notice["content"], "bob_fixc_notice");
    let notice_id = id_of(&notice["id"]);
    let mut desk = connect_as(&server, &carol).await;
    let mut phone = connect_as(&server, &alice).await;
    let (status, gone) = server
        .call(
            Method::DELETE,
            "/users/@me",
            &bob,
            Some(json!({ "password": PASSWORD })),
        )
        .await;
    assert_eq!(status, StatusCode::OK, "{gone}");
    for session in [&mut desk, &mut phone] {
        let wanted = notice_id.to_string();
        let update = tokio::time::timeout(
            Duration::from_secs(8),
            dispatch_where(session, "DM_MESSAGE_UPDATE", |data| {
                data["id"].as_str() == Some(wanted.as_str())
            }),
        )
        .await
        .ok()
        .flatten()
        .expect("the renamed notice reaches every open session");
        assert_eq!(update["content"], DELETED_NAME);
        assert_eq!(update["dm_id"], json!(group.to_string()));
        assert_eq!(update["edited"], false, "a renamed notice is not an edit");
        assert!(!update.to_string().contains("bob_fixc_notice"));
    }
    let (_, reloaded) = server
        .get(&format!("/dms/{group}/messages?limit=10"), &carol)
        .await;
    assert!(!reloaded.to_string().contains("bob_fixc_notice"));
    server.cleanup().await;
}

#[tokio::test]
async fn the_cleanup_counts_every_group_even_beyond_the_listed_conversations() {
    let server = spawn_server("fixcremain").await;
    let alice = server.register("alice_fixc_remain").await;
    let bob = server.register("bob_fixc_remain").await;
    let carol = server.register("carol_fixc_remain").await;
    befriend(&server, &alice, &bob).await;
    befriend(&server, &alice, &carol).await;
    let mut groups = Vec::new();
    for _ in 0..3 {
        let (status, group) = server.post("/dms", &alice, group_of(&[&bob, &carol])).await;
        assert_eq!(status, StatusCode::OK, "{group}");
        groups.push(id_of(&group["id"]));
    }
    let pool = &server.state.db.pool;
    let first = i64::try_from(groups[2].as_u64()).expect("group id") + 1;
    for offset in 0..200 {
        let dm = first + offset;
        sqlx::query("INSERT INTO dm_channels (id, is_group) VALUES (?, 0)")
            .bind(dm)
            .execute(pool)
            .await
            .expect("a one-to-one conversation");
        for member in [alice.id, bob.id] {
            sqlx::query("INSERT INTO dm_recipients (dm_id, user_id) VALUES (?, ?)")
                .bind(dm)
                .bind(i64::try_from(member.as_u64()).expect("member id"))
                .execute(pool)
                .await
                .expect("a recipient");
        }
    }
    let (status, listed) = server.get("/dms", &alice).await;
    assert_eq!(status, StatusCode::OK, "{listed}");
    let listed_groups = listed
        .as_array()
        .expect("dm list")
        .iter()
        .filter(|entry| entry["is_group"] == true)
        .count();
    assert_eq!(
        listed_groups, 0,
        "the groups fall beyond the listed conversations"
    );
    let (status, inactive) = server
        .get("/users/@me/inactive-groups?days=30", &alice)
        .await;
    assert_eq!(status, StatusCode::OK, "{inactive}");
    assert_eq!(
        inactive["group_count"], 3,
        "the remaining count includes every group: {inactive}"
    );
    let (status, left) = server
        .post(
            "/users/@me/groups/leave",
            &alice,
            json!({ "group_ids": [groups[1].to_string()], "silent": true }),
        )
        .await;
    assert_eq!(status, StatusCode::OK, "{left}");
    assert_eq!(left["failed"], json!([]), "{left}");
    let (_, inactive) = server
        .get("/users/@me/inactive-groups?days=30", &alice)
        .await;
    assert_eq!(inactive["group_count"], 2, "{inactive}");
    let (_, other) = server
        .get("/users/@me/inactive-groups?days=30", &carol)
        .await;
    assert_eq!(other["group_count"], 3, "{other}");
    server.cleanup().await;
}

#[tokio::test]
async fn a_failing_watcher_never_stops_the_next_alerts() {
    let (capture, _capturing) = crate::e2e_security::capture_logs().await;
    let (inbox, address) = push_service().await;
    let server = spawn_server_with("fixcalert", Some(address)).await;
    let broken_settings = server.register("ana_fixc_alert").await;
    let fine = server.register("cleo_fixc_alert").await;
    let friend = server.register("dora_fixc_alert").await;
    for watcher in [&broken_settings, &fine] {
        befriend(&server, watcher, &friend).await;
        let (status, watched) = server
            .call(
                Method::PUT,
                &format!("/users/@me/online-alerts/{}", friend.id),
                watcher,
                Some(json!({})),
            )
            .await;
        assert_eq!(status, StatusCode::OK, "{watched}");
    }
    let (status, saved) = server
        .patch(
            "/users/@me/settings",
            &broken_settings,
            json!({ "ui": { "theme": "dark" } }),
        )
        .await;
    assert_eq!(status, StatusCode::OK, "{saved}");
    sqlx::query("UPDATE user_ui_preferences SET updated_at = 'jamais' WHERE user_id = ?")
        .bind(raw_id(broken_settings.id))
        .execute(&server.state.db.pool)
        .await
        .expect("a damaged settings row");
    let mut fine_socket = connect_as(&server, &fine).await;
    let mut friend_socket = connect_as(&server, &friend).await;
    let alert = tokio::time::timeout(
        Duration::from_secs(8),
        dispatch_where(&mut fine_socket, "FRIEND_ONLINE", |_| true),
    )
    .await
    .ok()
    .flatten()
    .expect("the watcher after a failing one is still alerted");
    assert_eq!(alert["user_id"], json!(friend.id.to_string()));
    assert!(quiet_about(&mut friend_socket, "FRIEND_ONLINE")
        .await
        .is_none());
    let mut logged = String::new();
    for _ in 0..50 {
        logged = capture.text();
        if logged.contains("a friend online alert could not be delivered") {
            break;
        }
        tokio::time::sleep(Duration::from_millis(100)).await;
    }
    assert_eq!(
        logged
            .matches("a friend online alert could not be delivered")
            .count(),
        1,
        "{logged}"
    );
    assert!(inbox.lock().expect("inbox").is_empty());
    server.cleanup().await;
}

async fn chess_game(
    server: &ChessServer,
) -> (
    Player,
    Player,
    crate::e2e_j58_hs_b_chess_review::Peer,
    Snowflake,
    Snowflake,
    Snowflake,
) {
    let alice = server.register("alice_fixc_chess").await;
    let bob = server.register("bob_fixc_chess").await;
    let (guild_id, channel_id) = server.guild_channel(&alice, &[&bob]).await;
    let mut alice_ws = server.connect(&alice).await;
    let mut bob_ws = server.connect(&bob).await;
    let result_id = server
        .scholars_mate(channel_id, (&alice, &mut alice_ws), (&bob, &mut bob_ws))
        .await;
    (alice, bob, alice_ws, guild_id, channel_id, result_id)
}

fn engine_calls(log: &std::path::Path) -> usize {
    std::fs::read_to_string(log)
        .unwrap_or_default()
        .lines()
        .filter(|line| line.starts_with("go "))
        .count()
}

#[tokio::test]
async fn a_quick_request_after_a_failed_deep_serves_the_kept_review() {
    let log = scratch_log("fixc-kept");
    let server = spawn_chess(Some(engine("fast", &log).await)).await;
    let (alice, _bob, mut alice_ws, _, _, result_id) = chess_game(&server).await;
    let (status, queued) = server.review(result_id, &alice, json!({})).await;
    assert_eq!(status, StatusCode::OK, "{queued}");
    alice_ws.review_where(result_id, "ready").await;
    let (_, first) = server
        .get(&format!("/activities/results/{result_id}/review"), &alice)
        .await;
    let quick_depth = first["progress"]["depth"].as_u64().expect("quick depth");
    let kept_report = first["report"].clone();
    assert!(kept_report.is_object(), "{first}");
    sqlx::query(
        "UPDATE chess_game_reviews
         SET status = 'failed', error = 'engine_failed', profile = 'deep', depth = ?
         WHERE result_id = ?",
    )
    .bind(i64::try_from(quick_depth + 6).expect("depth"))
    .bind(raw_id(result_id))
    .execute(&server.state.db.pool)
    .await
    .expect("a failed deep relaunch over a kept review");
    let calls = engine_calls(&log);
    let (status, served) = server
        .review(result_id, &alice, json!({ "profile": "quick" }))
        .await;
    assert_eq!(status, StatusCode::OK, "{served}");
    assert_eq!(served["status"], "ready", "{served}");
    assert_eq!(served["profile"], "quick", "{served}");
    assert_eq!(served["depth"].as_u64(), Some(quick_depth), "{served}");
    assert!(served["error"].is_null(), "{served}");
    tokio::time::sleep(Duration::from_millis(400)).await;
    assert_eq!(
        engine_calls(&log),
        calls,
        "the kept review is not recomputed"
    );
    let (_, again) = server
        .get(&format!("/activities/results/{result_id}/review"), &alice)
        .await;
    assert_eq!(again["progress"]["status"], "ready", "{again}");
    assert_eq!(again["report"]["plies"], kept_report["plies"]);

    sqlx::query(
        "UPDATE chess_game_reviews
         SET status = 'failed', error = 'engine_failed', profile = 'deep', depth = ?
         WHERE result_id = ?",
    )
    .bind(i64::try_from(quick_depth + 6).expect("depth"))
    .bind(raw_id(result_id))
    .execute(&server.state.db.pool)
    .await
    .expect("a second failed deep relaunch");
    let (status, deep) = server
        .review(result_id, &alice, json!({ "profile": "deep" }))
        .await;
    assert_eq!(status, StatusCode::OK, "{deep}");
    assert_eq!(
        deep["status"], "queued",
        "a deep request after a failed deep recomputes: {deep}"
    );
    alice_ws.review_where(result_id, "ready").await;
    assert!(engine_calls(&log) > calls);
    rcord_server::app::wind_down(&server.state, None).await;
    let _ = std::fs::remove_file(&log);
}

#[tokio::test]
async fn a_deep_request_without_stockfish_is_refused_with_its_own_code() {
    let server = spawn_chess(None).await;
    let (alice, _bob, _ws, _, _, result_id) = chess_game(&server).await;
    let (status, refused) = server
        .review(result_id, &alice, json!({ "profile": "deep" }))
        .await;
    assert_eq!(status, StatusCode::BAD_REQUEST, "{refused}");
    assert_eq!(refused["code"], ENGINE_MISSING, "{refused}");
    let (status, quick) = server
        .review(result_id, &alice, json!({ "profile": "quick" }))
        .await;
    assert_eq!(status, StatusCode::OK, "{quick}");
    rcord_server::app::wind_down(&server.state, None).await;
}

const SUMMARY_MAX: usize = 49_152;

async fn longest_copy(
    server: &ChessServer,
    source: Snowflake,
    id: i64,
    channel_id: Snowflake,
    guild_id: Snowflake,
) -> (Snowflake, usize) {
    let pool = &server.state.db.pool;
    let (summary,): (String,) = sqlx::query_as("SELECT summary FROM activity_results WHERE id = ?")
        .bind(raw_id(source))
        .fetch_one(pool)
        .await
        .expect("archived game");
    let mut summary: Value = serde_json::from_str(&summary).expect("summary json");
    summary["record"]["termination"] = json!("agreement");
    summary["record"]["winner"] = Value::Null;
    let cycle = ["Nf3", "Nf6", "Ng1", "Ng8"];
    let mut plies = 4_000;
    let encoded = loop {
        let sans: Vec<&str> = (0..plies).map(|ply| cycle[ply % 4]).collect();
        let clocks: Vec<u64> = (0..plies)
            .map(|ply| 299_000 - (ply as u64 % 1_000) * 7)
            .collect();
        summary["record"]["sans"] = json!(sans);
        summary["record"]["clocks"] = json!(clocks);
        let encoded = summary.to_string();
        if encoded.len() < SUMMARY_MAX {
            break encoded;
        }
        plies -= 20;
    };
    sqlx::query(
        "INSERT INTO activity_results (id, session_id, activity_id, channel_id, guild_id, summary, created_at)
         VALUES (?, 1, 'rcord:chess', ?, ?, ?, 1)",
    )
    .bind(id)
    .bind(raw_id(channel_id))
    .bind(raw_id(guild_id))
    .bind(encoded)
    .execute(pool)
    .await
    .expect("a long game");
    (
        Snowflake::from_u64(u64::try_from(id).expect("copy id")),
        plies,
    )
}

#[tokio::test]
async fn games_beyond_the_pgn_and_report_caps_are_reviewed_and_cut_cleanly() {
    let log = scratch_log("fixc-long");
    let server = spawn_chess(Some(engine("fast", &log).await)).await;
    let (alice, _bob, mut alice_ws, guild_id, channel_id, result_id) = chess_game(&server).await;
    let (long, plies) = longest_copy(
        &server,
        result_id,
        raw_id(result_id) + 1,
        channel_id,
        guild_id,
    )
    .await;
    assert!(plies > 3_000, "{plies}");
    let (status, queued) = server.review(long, &alice, json!({})).await;
    assert_eq!(status, StatusCode::OK, "{plies} plies: {queued}");
    assert_eq!(queued["total_plies"], 300, "{queued}");
    let settled = alice_ws.review_settled(long).await;
    assert_eq!(settled["status"], "ready", "{plies} plies: {settled}");
    let (status, read) = server
        .get(&format!("/activities/results/{long}/review"), &alice)
        .await;
    assert_eq!(status, StatusCode::OK);
    let report = &read["report"];
    assert_eq!(report["total_plies"], plies);
    assert_eq!(report["analyzed_plies"], 300);
    assert_eq!(report["truncated"], true);
    let shown = report["plies"].as_array().expect("plies").len();
    assert!(
        (300..plies).contains(&shown),
        "the report is cut under its cap: {shown} of {plies}"
    );
    let (pgn, report_len): (String, i64) =
        sqlx::query_as("SELECT pgn, length(report) FROM chess_game_reviews WHERE result_id = ?")
            .bind(raw_id(long))
            .fetch_one(&server.state.db.pool)
            .await
            .expect("stored review");
    assert!(pgn.len() <= PGN_CAP, "{}", pgn.len());
    assert!(
        !pgn.contains("%clk"),
        "the clocks go first when the record is too long"
    );
    assert!(
        usize::try_from(report_len).expect("report") <= REPORT_CAP,
        "{report_len}"
    );
    let (status, annotated) = server
        .get(&format!("/activities/results/{long}/review/pgn"), &alice)
        .await;
    assert_eq!(status, StatusCode::OK, "{annotated}");
    assert!(annotated["pgn"]
        .as_str()
        .is_some_and(|text| !text.is_empty()));
    rcord_server::app::wind_down(&server.state, None).await;
    let _ = std::fs::remove_file(&log);
}

#[tokio::test]
async fn a_review_queued_with_names_read_before_an_account_deletion_is_never_stored() {
    let server = spawn_chess(None).await;
    let (alice, bob, _ws, _, _, result_id) = chess_game(&server).await;
    let pool = &server.state.db.pool;
    let (status, _) = server
        .call(
            Method::DELETE,
            "/users/@me",
            &bob,
            Some(json!({ "password": crate::e2e_j58_hs_b_chess_review::PASSWORD })),
        )
        .await;
    assert_eq!(status, StatusCode::OK);
    let stale_pgn = "[White \"alice_fixc_chess\"]\n[Black \"bob_fixc_chess\"]\n\n1. e4 *";
    let stale = rcord_db::repos::chess_reviews::Queued {
        result_id,
        algorithm: 1,
        profile: rcord_proto::chess_review::ChessReviewProfile::Quick,
        depth: 0,
        movetime_ms: 0,
        pgn: stale_pgn,
        total_plies: 7,
        now: 1,
    };
    let seat = |account: &Player| rcord_proto::ids::UserId::from_u64(account.id.as_u64());
    let read_before = [
        (seat(&alice), "alice_fixc_chess"),
        (seat(&bob), "bob_fixc_chess"),
    ];
    let queued = rcord_db::repos::chess_reviews::queue(pool, &stale, &read_before)
        .await
        .expect("queue");
    assert!(!queued, "names read before the deletion are refused");
    let (rows,): (i64,) =
        sqlx::query_as("SELECT COUNT(*) FROM chess_game_reviews WHERE pgn LIKE '%bob_fixc_chess%'")
            .fetch_one(pool)
            .await
            .expect("count");
    assert_eq!(rows, 0, "names read before the deletion are never stored");
    let tombstone = format!("deleted:{}", bob.id);
    let current_pgn = format!("[White \"alice_fixc_chess\"]\n[Black \"{tombstone}\"]\n\n1. e4 *");
    let current = rcord_db::repos::chess_reviews::Queued {
        pgn: &current_pgn,
        ..stale
    };
    let queued = rcord_db::repos::chess_reviews::queue(
        pool,
        &current,
        &[
            (seat(&alice), "alice_fixc_chess"),
            (seat(&bob), tombstone.as_str()),
        ],
    )
    .await
    .expect("queue");
    assert!(queued, "current names are kept");
    sqlx::query("DELETE FROM chess_game_reviews WHERE result_id = ?")
        .bind(raw_id(result_id))
        .execute(pool)
        .await
        .expect("cleared");
    let (status, launched) = server.review(result_id, &alice, json!({})).await;
    assert_eq!(status, StatusCode::OK, "{launched}");
    let (leaked,): (i64,) = sqlx::query_as(
        "SELECT COUNT(*) FROM chess_game_reviews WHERE pgn LIKE '%bob_fixc_chess%' OR report LIKE '%bob_fixc_chess%'",
    )
    .fetch_one(pool)
    .await
    .expect("count");
    assert_eq!(leaked, 0);
    rcord_server::app::wind_down(&server.state, None).await;
}
