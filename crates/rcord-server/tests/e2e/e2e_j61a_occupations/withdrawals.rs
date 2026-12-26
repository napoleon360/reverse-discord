use super::*;
use rcord_server::gateway::dispatcher::GatewayEvent;

const SLOW_CONNECTION: Duration = Duration::from_millis(150);
const BETWEEN_CHANGES: Duration = Duration::from_millis(400);
const UNDER_THE_RAIN: Duration = Duration::from_secs(12);
const WITHOUT_A_SWEEP: Duration = Duration::from_secs(5);
const SHORT: Duration = Duration::from_secs(2);
const BOT_CHECKS: Duration = Duration::from_secs(16);

impl Scene {
    async fn is_out(&self, limit: Duration) -> bool {
        within(limit, async || self.occupation_of(&self.guest).is_none()).await
    }

    pub(super) async fn voice_given_by_a_role(&self) -> String {
        let role = self
            .api
            .done(
                Method::POST,
                &format!("/guilds/{}/roles", self.room.guild_id),
                &self.owner,
                json!({ "name": "Voix", "permissions": Permissions::CONNECT.bits() }),
            )
            .await["id"]
            .snowflake()
            .expect("a role");
        let connect = Permissions::CONNECT;
        let none = Permissions::empty();
        for (target_id, allow, deny) in [(self.room.guild_id, none, connect), (role, connect, none)]
        {
            roles::upsert_overwrite(
                &self.state.db.pool,
                &ChannelOverwrite {
                    channel_id: self.room.channel_id,
                    target_id,
                    target_kind: OverwriteTarget::Role,
                    allow,
                    deny,
                },
            )
            .await
            .expect("overwrite");
        }
        let path = format!(
            "/guilds/{}/members/{}/roles/{role}",
            self.room.guild_id, self.guest.id
        );
        self.api
            .done(Method::PUT, &path, &self.owner, json!({}))
            .await;
        path
    }
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn a_right_withdrawn_ends_the_seat_while_other_changes_keep_falling_on_slow_readings() {
    let scene = Scene::with_relay(false).await;
    let carol = scene.api.authenticate("register", "carol_guest").await;
    guilds::add_member(&scene.state.db.pool, scene.room.guild_id, carol.id)
        .await
        .expect("a member");
    for member in [&scene.guest, &carol] {
        scene.api.join(member, scene.room).await;
    }
    let spared = scene.occupation_of(&carol);
    let mut load = Vec::new();
    for _ in 0..4 {
        let rights = scene.state.db.rights.clone();
        load.push(tokio::spawn(async move {
            while let Ok(held) = rights.acquire().await {
                tokio::time::sleep(SLOW_CONNECTION).await;
                drop(held);
            }
        }));
    }
    let state = scene.state.clone();
    let guild_id = scene.room.guild_id;
    load.push(tokio::spawn(async move {
        loop {
            voice_round::mark(&state, Mark::Guild(guild_id));
            tokio::time::sleep(BETWEEN_CHANGES).await;
        }
    }));
    scene
        .deny_quietly(scene.room, &scene.guest, Permissions::CONNECT)
        .await;
    let state = scene.state.clone();
    load.push(tokio::spawn(async move {
        change_followed(&state, guild_id).await;
    }));
    let out = scene.is_out(UNDER_THE_RAIN).await;
    for task in load {
        task.abort();
    }
    assert!(out, "still seated without the right");
    assert_eq!(scene.occupation_of(&carol), spared);
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn a_withdrawal_reaches_the_voice_even_when_the_rest_of_the_request_fails() {
    let scene = Scene::with_relay(false).await;
    let role = scene.voice_given_by_a_role().await;
    scene.api.join(&scene.guest, scene.room).await;
    scene.hide("guild_member_sanctions").await;
    let (status, _) = scene
        .api
        .call(Method::DELETE, &role, &scene.owner, json!({}))
        .await;
    scene.show("guild_member_sanctions").await;
    assert_eq!(status, StatusCode::INTERNAL_SERVER_ERROR);
    assert!(scene.is_out(WITHOUT_A_SWEEP).await, "role withdrawn");

    scene
        .api
        .done(Method::PUT, &role, &scene.owner, json!({}))
        .await;
    let mut gateway = scene.api.gateway(&scene.guest).await;
    scene.api.join(&scene.guest, scene.room).await;
    scene.hide("push_subscriptions").await;
    let (status, _) = scene
        .api
        .call(Method::POST, "/auth/logout", &scene.guest, json!({}))
        .await;
    scene.show("push_subscriptions").await;
    assert_eq!(status, StatusCode::INTERNAL_SERVER_ERROR);
    assert!(scene.is_out(WITHOUT_A_SWEEP).await, "signed out");
    assert!(gateway.closes_within(PROMPT).await, "gateway");
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn a_password_reset_by_mail_cuts_every_device_even_when_it_ends_in_an_error() {
    let scene = Scene::with_relay(false).await;
    let mut gateway = scene.api.gateway(&scene.guest).await;
    scene.api.join(&scene.guest, scene.room).await;
    let token = "ab".repeat(32);
    let now = i64::try_from(now_secs()).expect("a date");
    sqlx::query(
        "INSERT INTO account_tokens (token_hash, user_id, purpose, email, created_at, expires_at)
         VALUES (?, ?, 'password_reset', 'bob@example.org', ?, ?)",
    )
    .bind(sessions::token_hash(&token))
    .bind(scene.guest.id.as_u64() as i64)
    .bind(now)
    .bind(now + 600)
    .execute(&scene.state.db.pool)
    .await
    .expect("a link");
    scene.hide("login_lockouts").await;
    let asked = json!({ "token": token, "new_password": "une autre phrase secrete 42" });
    let (status, body) = scene
        .api
        .call(
            Method::POST,
            "/auth/password-reset/confirm",
            &scene.guest,
            asked,
        )
        .await;
    scene.show("login_lockouts").await;
    assert_eq!(status, StatusCode::INTERNAL_SERVER_ERROR, "{body}");
    assert!(scene.is_out(WITHOUT_A_SWEEP).await);
    assert!(gateway.closes_within(PROMPT).await);
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn a_device_disowned_from_a_login_alert_is_cut_even_when_the_alert_cannot_be_updated() {
    let scene = Scene::with_relay(false).await;
    rcord_server::system::ensure(&scene.state)
        .await
        .expect("the account that writes the alerts");
    let phone = scene.phone().await;
    let pool = &scene.state.db.pool;
    let alert = async || {
        sqlx::query_scalar::<_, i64>(
            "SELECT c.message_id FROM system_notice_cards c
             JOIN sessions s ON s.id = c.session_id
             WHERE c.kind = 'login_alert' AND s.token_hash = ?",
        )
        .bind(sessions::token_hash(&phone.token))
        .fetch_optional(pool)
        .await
        .expect("the alerts")
    };
    assert!(within(PROMPT, async || alert().await.is_some()).await);
    let message_id = alert().await.expect("an alert");
    let mut gateway = scene.api.gateway(&phone).await;
    scene.api.join(&phone, scene.room).await;
    sqlx::query(
        "CREATE TRIGGER refused BEFORE UPDATE ON system_notice_cards
         BEGIN SELECT RAISE(ABORT, 'refused'); END",
    )
    .execute(pool)
    .await
    .expect("a trigger");
    let path = format!("/system/notices/{message_id}/revoke-session");
    let (status, body) = scene
        .api
        .call(Method::POST, &path, &scene.guest, json!({}))
        .await;
    assert_eq!(status, StatusCode::INTERNAL_SERVER_ERROR, "{body}");
    assert!(scene.is_out(WITHOUT_A_SWEEP).await);
    assert!(gateway.closes_within(PROMPT).await);
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn a_lockdown_ends_at_once_the_seats_of_the_newcomers_it_holds() {
    let scene = Scene::with_relay(false).await;
    let guild = format!("/guilds/{}", scene.room.guild_id);
    let rule = json!({
        "name": "Vague",
        "trigger_type": "raid",
        "trigger_metadata": { "join_threshold": 4, "join_window_secs": 60, "lockdown_secs": 600 },
        "actions": [{ "type": "hold_newcomers" }],
        "enabled": true
    });
    let rules = format!("{guild}/automod/rules");
    scene
        .api
        .done(Method::POST, &rules, &scene.owner, rule)
        .await;
    let invites = format!("{guild}/invites");
    let invite = scene
        .api
        .done(Method::POST, &invites, &scene.owner, json!({}))
        .await;
    let entry = format!("/invites/{}", invite["code"].as_str().expect("a code"));
    let mut wave = Vec::new();
    for name in ["vague_un", "vague_deux", "vague_trois", "vague_quatre"] {
        let newcomer = scene.api.authenticate("register", name).await;
        scene
            .api
            .done(Method::POST, &entry, &newcomer, json!({}))
            .await;
        if wave.len() < 2 {
            scene.api.join(&newcomer, scene.room).await;
        }
        wave.push(newcomer);
    }
    for newcomer in &wave[..2] {
        let gone = within(WITHOUT_A_SWEEP, async || {
            scene.occupation_of(newcomer).is_none()
        })
        .await;
        assert!(gone, "a newcomer kept its seat");
    }
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn a_bot_keeps_its_gateway_and_its_seat_while_every_common_connection_is_taken() {
    let scene = Scene::with_patience(false, None, Some(SHORT)).await;
    let bot = scene.bot().await;
    let mut played = scene.api.gateway(&bot.account).await;
    let _organ = scene.seat_bot(&bot, &mut played).await;
    tokio::time::sleep(SHORT).await;
    let mut taken = Vec::new();
    for _ in 0..POOLED_CONNECTIONS {
        taken.push(scene.state.db.pool.acquire().await.expect("a connection"));
    }
    let signal = GatewayEvent::user(bot.account.id, "SESSIONS_REVOKED", json!({}));
    scene.state.events.send(signal).expect("a listener");
    let closed = played.closes_within(BOT_CHECKS).await;
    drop(taken);
    assert!(!closed);
    assert!(scene.occupation_of(&bot.account).is_some());
}

impl Scene {
    async fn refuse(&self, event: &str) {
        sqlx::query(&format!(
            "CREATE TRIGGER refused BEFORE {event} BEGIN SELECT RAISE(ABORT, 'refused'); END"
        ))
        .execute(&self.state.db.pool)
        .await
        .expect("a trigger");
    }

    async fn bot_of_the_guest(&self) -> (Bot, Gateway, Link) {
        let bot = self.bot().await;
        sqlx::query("UPDATE applications SET owner_id = ? WHERE id = ?")
            .bind(self.guest.id.as_u64() as i64)
            .bind(bot.application_id.as_u64() as i64)
            .execute(&self.state.db.pool)
            .await
            .expect("another owner");
        let mut gateway = self.api.gateway(&bot.account).await;
        let link = self.seat_bot(&bot, &mut gateway).await;
        (bot, gateway, link)
    }

    pub(super) async fn owner_runs_the_instance(&self) {
        for statement in [
            "UPDATE users SET is_instance_admin = 1, totp_enabled = 1 WHERE id = ?",
            "UPDATE sessions SET sudo_until = expires_at WHERE user_id = ?",
        ] {
            sqlx::query(statement)
                .bind(self.owner.id.as_u64() as i64)
                .execute(&self.state.db.pool)
                .await
                .expect("an administrator");
        }
    }

    async fn both_are_out(&self, bot: &Bot) -> bool {
        within(WITHOUT_A_SWEEP, async || {
            self.occupation_of(&self.guest).is_none() && self.occupation_of(&bot.account).is_none()
        })
        .await
    }
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn a_suspended_account_loses_its_seat_and_its_bots_even_when_the_request_fails() {
    let scene = Scene::with_relay(false).await;
    let (bot, mut played, _organ) = scene.bot_of_the_guest().await;
    let mut gateway = scene.api.gateway(&scene.guest).await;
    scene.api.join(&scene.guest, scene.room).await;
    scene.owner_runs_the_instance().await;
    let path = format!("/admin/users/{}", scene.guest.id);
    let suspend = async || {
        let asked = json!({ "is_disabled": true });
        let answer = scene.api.call(Method::PATCH, &path, &scene.owner, asked);
        answer.await.0
    };

    scene.hide("applications").await;
    let status = suspend().await;
    scene.show("applications").await;
    assert_eq!(status, StatusCode::INTERNAL_SERVER_ERROR);
    let disabled: i64 = sqlx::query_scalar("SELECT is_disabled FROM users WHERE id = ?")
        .bind(scene.guest.id.as_u64() as i64)
        .fetch_one(&scene.state.db.pool)
        .await
        .expect("the account");
    assert_eq!(disabled, 0, "suspended without its bots");

    scene.refuse("UPDATE OF revoked ON sessions").await;
    assert_eq!(suspend().await, StatusCode::INTERNAL_SERVER_ERROR);
    assert!(scene.both_are_out(&bot).await);
    assert!(gateway.closes_within(PROMPT).await, "the account");
    assert!(played.closes_within(PROMPT).await, "its bot");
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn a_deleted_account_takes_its_bots_out_even_when_they_cannot_be_erased() {
    let scene = Scene::with_relay(false).await;
    let (bot, mut played, _organ) = scene.bot_of_the_guest().await;
    scene.api.join(&scene.guest, scene.room).await;
    scene.refuse("DELETE ON applications").await;
    scene
        .api
        .done(
            Method::DELETE,
            "/users/@me",
            &scene.guest,
            json!({ "password": PASSWORD }),
        )
        .await;
    assert!(scene.both_are_out(&bot).await);
    assert!(played.closes_within(PROMPT).await);
}
