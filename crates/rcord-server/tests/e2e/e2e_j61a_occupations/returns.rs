use super::*;
use rcord_proto::error::VOICE_SEAT_ENDED_CODE;
use rcord_server::gateway::presence;

const OP_VOICE_STATE: u64 = 4;
const READING: Duration = Duration::from_millis(400);

impl Room {
    fn again(self) -> Value {
        json!({ "guild_id": self.guild_id, "channel_id": self.channel_id, "returning": true })
    }
}

impl Scene {
    async fn returns(&self, device: &Account, room: Room) -> (StatusCode, Value) {
        self.api
            .call(Method::POST, "/voice/join", device, room.again())
            .await
    }

    async fn is_kept_out(&self, device: &Account, room: Room, why: &str) {
        let before = self.occupation_of(device);
        let (status, answer) = self.returns(device, room).await;
        assert_eq!(status, StatusCode::CONFLICT, "{why}: {answer}");
        assert_eq!(answer["code"], VOICE_SEAT_ENDED_CODE, "{why}: {answer}");
        assert_eq!(self.occupation_of(device), before, "{why}");
    }

    async fn comes_back(&self, device: &Account, room: Room, to: Room, why: &str) {
        let (status, answer) = self.returns(device, room).await;
        assert_eq!(status, StatusCode::OK, "{why}: {answer}");
        assert_eq!(
            answer["channel_id"].snowflake(),
            Some(to.channel_id),
            "{why}"
        );
        let seat = self.state.voice.get(device.id).expect("a seat");
        assert_eq!(seat.channel_id, to.channel_id, "{why}");
    }

    async fn is_cut_off(&self, gateway: Gateway, account: &Account) {
        drop(gateway);
        assert!(
            within(PATIENCE, async || {
                !presence::is_connected(account.id) && self.occupation_of(account).is_none()
            })
            .await,
            "the seat ends with the last gateway"
        );
    }

    async fn disconnects(&self, account: &Account) {
        let path = format!("/guilds/{}/voice-states/{}", self.room.guild_id, account.id);
        self.api
            .done(
                Method::PATCH,
                &path,
                &self.owner,
                json!({ "disconnect": true }),
            )
            .await;
    }
}

#[tokio::test]
async fn a_member_put_out_by_a_moderator_never_comes_back_without_asking() {
    let scene = Scene::with_relay(false).await;
    let gateway = scene.api.gateway(&scene.guest).await;
    scene.api.join(&scene.guest, scene.room).await;
    scene.disconnects(&scene.guest).await;
    let room = scene.room;
    scene.is_kept_out(&scene.guest, room, "put out").await;
    drop(gateway);
    assert!(within(PATIENCE, async || !presence::is_connected(scene.guest.id)).await);
    scene.is_kept_out(&scene.guest, room, "cut off after").await;
    let phone = scene.phone().await;
    scene.is_kept_out(&phone, room, "another device").await;
    scene.api.join(&scene.guest, room).await;
    scene
        .comes_back(&scene.guest, room, room, "seated again by choice")
        .await;
}

#[tokio::test]
async fn an_entry_refused_elsewhere_does_not_give_back_the_seat_that_was_ended() {
    let scene = Scene::with_relay(false).await;
    let closed = scene
        .api
        .voice_channel(&scene.owner, scene.room.guild_id, "Ailleurs")
        .await;
    scene
        .deny_quietly(closed, &scene.guest, Permissions::CONNECT)
        .await;
    scene.api.join(&scene.guest, scene.room).await;
    let elsewhere = json!({ "guild_id": closed.guild_id, "channel_id": closed.channel_id });
    let refused = scene.enters(&scene.guest, &elsewhere).await;
    assert_eq!(refused, StatusCode::FORBIDDEN);
    scene
        .comes_back(&scene.guest, scene.room, scene.room, "still seated")
        .await;
    scene.disconnects(&scene.guest).await;
    let refused = scene.enters(&scene.guest, &elsewhere).await;
    assert_eq!(refused, StatusCode::FORBIDDEN);
    scene
        .is_kept_out(&scene.guest, scene.room, "refused elsewhere")
        .await;
}

#[tokio::test]
async fn a_member_who_left_by_choice_never_comes_back_without_asking() {
    let scene = Scene::with_relay(false).await;
    scene.api.join(&scene.guest, scene.room).await;
    scene.leave(&scene.guest).await;
    scene
        .is_kept_out(&scene.guest, scene.room, "left by choice")
        .await;
}

#[tokio::test]
async fn only_the_device_cut_off_finds_its_seat_again() {
    let scene = Scene::with_relay(false).await;
    let phone = scene.phone().await;
    let gateway = scene.api.gateway(&scene.guest).await;
    scene.api.join(&scene.guest, scene.room).await;
    let seated = scene.device(&scene.guest);
    scene.is_cut_off(gateway, &scene.guest).await;
    scene
        .is_kept_out(&phone, scene.room, "never held the seat")
        .await;
    scene
        .comes_back(&scene.guest, scene.room, scene.room, "cut off")
        .await;
    assert_eq!(scene.device(&scene.guest), seated);
}

#[tokio::test]
async fn a_member_moved_while_out_of_reach_comes_back_where_the_moderator_put_them() {
    let scene = Scene::with_relay(false).await;
    let elsewhere = scene
        .api
        .voice_channel(&scene.owner, scene.room.guild_id, "Ailleurs")
        .await;
    let gateway = scene.api.gateway(&scene.guest).await;
    scene.api.join(&scene.guest, scene.room).await;
    scene.moves(&scene.guest, elsewhere).await;
    scene
        .comes_back(&scene.guest, scene.room, elsewhere, "moved")
        .await;
    scene.is_cut_off(gateway, &scene.guest).await;
    scene
        .comes_back(&scene.guest, scene.room, elsewhere, "moved then cut off")
        .await;
}

#[tokio::test]
async fn a_device_never_takes_back_the_seat_another_one_took() {
    let scene = Scene::with_relay(false).await;
    let phone = scene.phone().await;
    scene.api.join(&scene.guest, scene.room).await;
    let computer = scene.device(&scene.guest);
    scene.api.join(&phone, scene.room).await;
    let handset = scene.device(&phone);
    assert_ne!(computer, handset);
    scene
        .is_kept_out(&scene.guest, scene.room, "taken by the phone")
        .await;
    assert_eq!(scene.device(&phone), handset);
    scene
        .comes_back(&phone, scene.room, scene.room, "its own seat")
        .await;
    scene.api.join(&scene.guest, scene.room).await;
    assert_eq!(scene.device(&scene.guest), computer, "asked by the person");
}

#[tokio::test]
async fn a_removal_received_while_a_device_is_coming_back_wins() {
    let scene = Scene::with_relay(false).await;
    scene.api.join(&scene.guest, scene.room).await;
    let rights = &scene.state.db.rights;
    let mut taken = Vec::new();
    for _ in 0..rights.options().get_max_connections() {
        taken.push(rights.acquire().await.expect("a connection"));
    }
    let returning = scene.returns(&scene.guest, scene.room);
    tokio::pin!(returning);
    let early = tokio::time::timeout(READING, &mut returning).await;
    assert!(early.is_err(), "answered before the rights were read");
    scene.disconnects(&scene.guest).await;
    drop(taken);
    let (status, answer) = returning.await;
    assert_eq!(status, StatusCode::CONFLICT, "{answer}");
    assert_eq!(answer["code"], VOICE_SEAT_ENDED_CODE, "{answer}");
    assert!(scene.state.voice.get(scene.guest.id).is_none());
}

#[tokio::test]
async fn a_server_that_remembers_no_departure_lets_a_device_come_back_with_its_rights_checked() {
    let scene = Scene::with_relay(false).await;
    scene
        .comes_back(&scene.guest, scene.room, scene.room, "after a restart")
        .await;
    let scene = Scene::with_relay(false).await;
    scene
        .deny_quietly(scene.room, &scene.guest, Permissions::CONNECT)
        .await;
    let (status, answer) = scene.returns(&scene.guest, scene.room).await;
    assert_eq!(status, StatusCode::FORBIDDEN, "{answer}");
    assert!(scene.state.voice.get(scene.guest.id).is_none());
}

async fn told(gateway: &mut Gateway, patience: Duration) -> Option<Snowflake> {
    let update = gateway.dispatch("VOICE_STATE_UPDATE", patience).await?;
    assert!(update["user_id"].is_string() && update["channel_id"].is_string());
    update["channel_id"].snowflake()
}

#[tokio::test]
async fn a_device_that_holds_the_seat_is_never_told_to_leave_when_it_moves_or_mutes() {
    let scene = Scene::with_relay(false).await;
    let elsewhere = scene
        .api
        .voice_channel(&scene.owner, scene.room.guild_id, "Ailleurs")
        .await;
    let mut gateway = scene.api.gateway(&scene.guest).await;
    for (round, room) in [scene.room, elsewhere, scene.room, scene.room]
        .into_iter()
        .enumerate()
    {
        scene.api.join(&scene.guest, room).await;
        assert_eq!(told(&mut gateway, PATIENCE).await, Some(room.channel_id));
        for muted in [true, false] {
            let flags = json!({
                "guild_id": room.guild_id,
                "channel_id": room.channel_id,
                "self_mute": muted,
                "self_deaf": round == 1,
                "self_stream": false,
                "self_video": false,
            });
            gateway.send(OP_VOICE_STATE, flags).await;
            assert_eq!(told(&mut gateway, PATIENCE).await, Some(room.channel_id));
        }
    }
    for room in [elsewhere, scene.room] {
        scene.moves(&scene.guest, room).await;
        assert_eq!(told(&mut gateway, PATIENCE).await, Some(room.channel_id));
    }
    assert_eq!(told(&mut gateway, READING).await, None);
}

#[tokio::test]
async fn a_device_without_the_seat_never_starts_nor_stops_the_video_of_the_one_that_holds_it() {
    let scene = Scene::with_relay(false).await;
    let stream = Permissions::STREAM;
    scene
        .set_quietly(scene.room, scene.guest.id, stream, Permissions::empty())
        .await;
    let phone = scene.phone().await;
    scene.api.join(&scene.guest, scene.room).await;
    scene.api.join(&phone, scene.room).await;
    let video = async |device: &Account, shown: bool| {
        let body = json!({ "self_video": shown, "self_stream": shown });
        let (status, _) = scene
            .api
            .call(Method::PATCH, "/voice/state", device, body)
            .await;
        let seat = scene.state.voice.get(phone.id).expect("a seat");
        (status, seat.self_video, seat.self_stream)
    };
    let refused = StatusCode::BAD_REQUEST;
    assert_eq!(video(&scene.guest, true).await, (refused, false, false));
    assert_eq!(video(&phone, true).await, (StatusCode::OK, true, true));
    assert_eq!(video(&scene.guest, false).await, (refused, true, true));
    assert_eq!(video(&phone, false).await, (StatusCode::OK, false, false));
}

#[tokio::test]
async fn a_call_that_ended_during_a_cut_is_neither_taken_up_nor_rung_again() {
    for (ending, status, rings) in [
        ("nobody hung up", StatusCode::OK, false),
        ("the other hung up", StatusCode::CONFLICT, false),
        ("both were cut off", StatusCode::OK, true),
    ] {
        let scene = Scene::with_relay(false).await;
        scene.befriend(&scene.guest).await;
        let direct = scene.conversation(&[&scene.guest]).await;
        let mut back = direct.clone();
        back["returning"] = json!(true);
        let mut listening = scene.api.gateway(&scene.owner).await;
        let gateway = scene.api.gateway(&scene.guest).await;
        for account in [&scene.owner, &scene.guest] {
            scene.call(account, &direct).await;
        }
        scene.is_cut_off(gateway, &scene.guest).await;
        if ending == "the other hung up" {
            scene.leave(&scene.owner).await;
        } else if ending == "both were cut off" {
            scene.is_cut_off(listening, &scene.owner).await;
            listening = scene.api.gateway(&scene.owner).await;
        }
        listening.overheard(READING).await;
        assert_eq!(scene.enters(&scene.guest, &back).await, status, "{ending}");
        let events = listening.overheard(READING).await;
        let rang = events.iter().any(|(event, _)| event == "CALL_RINGING");
        assert_eq!(rang, rings, "{ending}: {events:?}");
        assert_eq!(scene.enters(&scene.guest, &direct).await, StatusCode::OK);
    }
}
