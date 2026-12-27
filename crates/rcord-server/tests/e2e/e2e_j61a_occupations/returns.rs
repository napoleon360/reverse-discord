use super::*;
use rcord_db::repos::{channels, voice_places as stored_places};
use rcord_proto::error::{
    VOICE_ENCRYPTION_REQUIRED_CODE, VOICE_RIGHTS_UNREADABLE_CODE, VOICE_SEAT_ENDED_CODE,
};
use rcord_server::app::wind_down;
use rcord_server::gateway::presence;
use rcord_server::maintenance;

const OP_VOICE_STATE: u64 = 4;
const READING: Duration = Duration::from_millis(400);
const WRITTEN: Duration = Duration::from_millis(1_500);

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

    pub(super) async fn is_cut_off(&self, gateway: Gateway, account: &Account) {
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
async fn an_entry_chosen_after_a_cut_takes_the_place_of_the_return_even_when_it_is_refused() {
    let scene = Scene::with_relay(false).await;
    let closed = scene
        .api
        .voice_channel(&scene.owner, scene.room.guild_id, "Ailleurs")
        .await;
    scene
        .deny_quietly(closed, &scene.guest, Permissions::CONNECT)
        .await;
    let gateway = scene.api.gateway(&scene.guest).await;
    scene.api.join(&scene.guest, scene.room).await;
    scene.is_cut_off(gateway, &scene.guest).await;
    let refused = scene.enters(&scene.guest, &closed.target()).await;
    assert_eq!(refused, StatusCode::FORBIDDEN);
    scene
        .is_kept_out(&scene.guest, scene.room, "chose elsewhere")
        .await;
    scene.api.join(&scene.guest, scene.room).await;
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

impl Scene {
    async fn written(&self, account: &Account) -> bool {
        let stored = stored_places::all(&self.state.db.pool)
            .await
            .expect("the places written down");
        stored.iter().any(|(user_id, _)| *user_id == account.id)
    }
}

#[tokio::test]
async fn a_restarted_server_gives_a_place_back_only_to_the_device_it_wrote_down_and_reads_its_rights(
) {
    let mut scene = Scene::with_relay(false).await;
    let phone = scene.phone().await;
    scene.api.join(&scene.guest, scene.room).await;
    scene.restarts().await;
    let room = scene.room;
    scene.is_kept_out(&phone, room, "another device").await;
    scene.is_kept_out(&scene.owner, room, "never seated").await;
    scene
        .comes_back(&scene.guest, room, room, "seated before")
        .await;
    scene.restarts().await;
    scene
        .deny_quietly(room, &scene.guest, Permissions::CONNECT)
        .await;
    let (status, answer) = scene.returns(&scene.guest, room).await;
    assert_eq!(status, StatusCode::FORBIDDEN, "{answer}");
    assert!(scene.state.voice.get(scene.guest.id).is_none());
    assert!(within(PATIENCE, async || !scene.written(&scene.guest).await).await);
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn a_right_withdrawn_after_a_restart_is_not_forgotten_when_it_is_given_back() {
    let mut scene = Scene::with_relay(false).await;
    let (room, nothing) = (scene.room, Permissions::empty());
    for withdrawn in [false, true] {
        scene.api.join(&scene.guest, room).await;
        scene.restarts().await;
        let guest = &scene.guest;
        let back = scene.api.gateway(guest).await;
        if withdrawn {
            scene
                .set_quietly(room, guest.id, nothing, Permissions::CONNECT)
                .await;
        }
        read_again(&scene.state).await;
        scene.set_quietly(room, guest.id, nothing, nothing).await;
        if withdrawn {
            scene.is_kept_out(guest, room, "withdrawn").await;
        } else {
            scene.comes_back(guest, room, room, "never withdrawn").await;
        }
        scene.is_cut_off(back, guest).await;
    }
}

#[tokio::test]
async fn someone_excluded_while_away_stays_out_after_a_restart_until_they_click() {
    let mut site = Installation::at("places", server_program());
    let server = site.serve().await;
    let api = Api::at(site.http);
    let owner = api.authenticate("register", "alice_host").await;
    let excluded = api.authenticate("register", "bob_excluded").await;
    let spared = api.authenticate("register", "carol_spared").await;
    let room = api.room(&owner, &[&excluded, &spared]).await;
    let returns = async |device: &Account| {
        let body = room.again();
        api.call(Method::POST, "/voice/join", device, body).await
    };
    for person in [&excluded, &spared] {
        let away = api.gateway(person).await;
        api.join(person, room).await;
        let mut watching = api.gateway(&owner).await;
        drop(away);
        let left = watching.dispatch("VOICE_STATE_UPDATE", PATIENCE).await;
        let left = left.expect("the departure of the one cut off");
        assert_eq!(left["user_id"].snowflake(), Some(person.id));
        assert!(left["channel_id"].is_null());
    }
    let path = format!("/guilds/{}/voice-states/{}", room.guild_id, excluded.id);
    let body = json!({ "disconnect": true });
    api.done(Method::PATCH, &path, &owner, body).await;
    drop(server);

    let server = site.serve().await;
    let (status, answer) = returns(&excluded).await;
    assert_eq!(status, StatusCode::CONFLICT, "{answer}");
    assert_eq!(answer["code"], VOICE_SEAT_ENDED_CODE, "{answer}");
    let (status, answer) = returns(&spared).await;
    assert_eq!(status, StatusCode::OK, "{answer}");
    api.join(&excluded, room).await;
    tokio::time::sleep(WRITTEN).await;
    drop(server);

    let _server = site.serve().await;
    let (status, answer) = returns(&excluded).await;
    assert_eq!(status, StatusCode::OK, "a click erased it: {answer}");
}

#[tokio::test]
async fn an_unreadable_table_of_places_stops_returns_but_neither_clicks_nor_exclusions() {
    let mut scene = Scene::with_relay(false).await;
    for clicks in [true, false] {
        scene.api.join(&scene.guest, scene.room).await;
        voice_places::wind_down(&scene.state).await;
        assert!(scene.written(&scene.guest).await);
        scene.starts_again().await;
        scene.hide("voice_places").await;
        let (status, answer) = scene.returns(&scene.guest, scene.room).await;
        assert_eq!(status, StatusCode::SERVICE_UNAVAILABLE, "{answer}");
        assert_eq!(answer["code"], VOICE_RIGHTS_UNREADABLE_CODE, "{answer}");
        if clicks {
            scene.api.join(&scene.guest, scene.room).await;
            scene.disconnects(&scene.guest).await;
        } else {
            let (guild_id, guest) = (scene.room.guild_id, scene.guest.id);
            let path = format!("/guilds/{guild_id}/voice-states/{guest}");
            let body = json!({ "disconnect": true });
            let answered = scene
                .api
                .call(Method::PATCH, &path, &scene.owner, body)
                .await;
            assert_eq!(answered.0, StatusCode::BAD_REQUEST, "nobody is known yet");
        }
        assert!(scene.state.voice.get(scene.guest.id).is_none());
        scene.show("voice_places").await;
        scene
            .is_kept_out(&scene.guest, scene.room, "disconnected meanwhile")
            .await;
    }
    scene.api.join(&scene.guest, scene.room).await;
}

#[tokio::test]
async fn an_end_the_database_refused_is_written_when_the_server_stops() {
    let mut scene = Scene::with_relay(false).await;
    scene.restarts().await;
    scene.api.join(&scene.guest, scene.room).await;
    assert!(within(PATIENCE, async || scene.written(&scene.guest).await).await);
    scene.hide("voice_places").await;
    scene.disconnects(&scene.guest).await;
    scene.show("voice_places").await;
    assert!(scene.written(&scene.guest).await);
    wind_down(&scene.state, None).await;
    assert!(!scene.written(&scene.guest).await);
}

#[tokio::test]
async fn an_end_is_erased_from_the_table_before_its_answer() {
    let mut scene = Scene::with_relay(false).await;
    scene.restarts().await;
    for _ in 0..12 {
        scene.api.join(&scene.guest, scene.room).await;
        scene.leave(&scene.guest).await;
        assert!(!scene.written(&scene.guest).await);
    }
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
    let mut other = scene.api.gateway(&scene.guest).await;
    let mut holder = scene.api.gateway(&phone).await;
    let says = async |gateway: &mut Gateway, shown: bool, muted: bool| {
        let flags = json!({
            "guild_id": scene.room.guild_id,
            "channel_id": scene.room.channel_id,
            "self_mute": muted,
            "self_deaf": false,
            "self_stream": shown,
            "self_video": shown,
        });
        gateway.send(OP_VOICE_STATE, flags).await;
        let read = async || scene.state.voice.get(phone.id).expect("a seat");
        let followed = within(PROMPT, async || read().await.self_mute == muted).await;
        let seat = read().await;
        (followed, seat.self_video, seat.self_stream)
    };
    assert_eq!(says(&mut other, true, true).await, (false, false, false));
    assert_eq!(video(&phone, true).await, (StatusCode::OK, true, true));
    assert_eq!(says(&mut holder, true, true).await, (true, true, true));
    assert_eq!(says(&mut other, false, false).await, (false, true, true));
    assert_eq!(says(&mut holder, false, false).await, (true, false, false));
}

#[tokio::test]
async fn a_simple_cut_always_gives_the_seat_back_to_the_device_that_held_it() {
    let scene = Scene::with_relay(false).await;
    let room = scene.room;
    let login = json!({ "username": "bob_guest", "password": PASSWORD });
    let opened: Value = scene
        .api
        .client
        .post(format!("{}/api/v1/auth/login", scene.api.http))
        .json(&login)
        .send()
        .await
        .expect("a login")
        .json()
        .await
        .expect("a session");
    let device = |session: &Value| Account {
        token: session["token"].as_str().expect("a token").to_owned(),
        id: scene.guest.id,
    };
    let computer = device(&opened);
    let early = scene.api.gateway(&computer).await;
    scene.api.join(&computer, room).await;
    let late = scene.api.gateway(&computer).await;
    scene
        .comes_back(&computer, room, room, "before the cut was seen")
        .await;
    drop(early);
    tokio::time::sleep(READING).await;
    assert!(scene.occupation_of(&computer).is_some());

    let other = scene.api.gateway(&scene.guest).await;
    drop(late);
    tokio::time::sleep(READING).await;
    scene
        .comes_back(&computer, room, room, "another device stayed connected")
        .await;
    scene.is_cut_off(other, &computer).await;
    let (status, renewed) = scene
        .api
        .call(
            Method::POST,
            "/auth/refresh",
            &computer,
            json!({ "refresh_token": opened["refresh_token"] }),
        )
        .await;
    assert_eq!(status, StatusCode::OK, "{renewed}");
    let renewed = device(&renewed);
    assert_ne!(renewed.token, computer.token);
    scene
        .comes_back(&renewed, room, room, "the session was renewed")
        .await;

    assert!(voice_state::cut_off(&scene.state, scene.guest.id));
    let (left, right) = tokio::join!(scene.returns(&renewed, room), scene.returns(&renewed, room));
    assert_eq!((left.0, right.0), (StatusCode::OK, StatusCode::OK));
    assert!(scene.occupation_of(&renewed).is_some());
}

#[tokio::test]
async fn a_cut_during_a_return_asks_to_try_again_and_never_ends_the_seat() {
    let scene = Scene::with_relay(false).await;
    scene.befriend(&scene.guest).await;
    let direct = scene.conversation(&[&scene.guest]).await;
    let mut back = direct.clone();
    back["returning"] = json!(true);
    scene.call(&scene.owner, &direct).await;
    let gateway = scene.api.gateway(&scene.guest).await;
    scene.call(&scene.guest, &direct).await;
    let rights = &scene.state.db.rights;
    let mut taken = Vec::new();
    for _ in 0..rights.options().get_max_connections() {
        taken.push(rights.acquire().await.expect("a connection"));
    }
    let returning = scene
        .api
        .call(Method::POST, "/voice/join", &scene.guest, back.clone());
    tokio::pin!(returning);
    let early = tokio::time::timeout(READING, &mut returning).await;
    assert!(early.is_err(), "answered before the rights were read");
    scene.is_cut_off(gateway, &scene.guest).await;
    drop(taken);
    let (status, answer) = returning.await;
    assert_eq!(status, StatusCode::SERVICE_UNAVAILABLE, "{answer}");
    assert_eq!(answer["code"], VOICE_RIGHTS_UNREADABLE_CODE, "{answer}");
    assert_eq!(scene.enters(&scene.guest, &back).await, StatusCode::OK);
}

#[tokio::test]
async fn a_channel_chosen_during_a_cut_says_so_and_leaves_the_way_back_to_the_seat_before() {
    let scene = Scene::with_relay(false).await;
    let elsewhere = scene
        .api
        .voice_channel(&scene.owner, scene.room.guild_id, "Ailleurs")
        .await;
    let gateway = scene.api.gateway(&scene.guest).await;
    scene.api.join(&scene.guest, scene.room).await;
    let rights = &scene.state.db.rights;
    let mut taken = Vec::new();
    for _ in 0..rights.options().get_max_connections() {
        taken.push(rights.acquire().await.expect("a connection"));
    }
    let chosen = scene.api.call(
        Method::POST,
        "/voice/join",
        &scene.guest,
        elsewhere.target(),
    );
    tokio::pin!(chosen);
    let early = tokio::time::timeout(READING, &mut chosen).await;
    assert!(early.is_err(), "answered before the rights were read");
    scene.is_cut_off(gateway, &scene.guest).await;
    drop(taken);
    let (status, answer) = chosen.await;
    assert_eq!(
        (status, answer["code"].as_i64()),
        (StatusCode::BAD_REQUEST, Some(40_166)),
        "{answer}"
    );
    let (status, answer) = scene.returns(&scene.guest, scene.room).await;
    assert_eq!(status, StatusCode::OK, "{answer}");
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn a_channel_chosen_while_a_return_is_pending_is_the_one_the_person_gets() {
    let scene = Scene::with_relay(false).await;
    let elsewhere = scene
        .api
        .voice_channel(&scene.owner, scene.room.guild_id, "Ailleurs")
        .await;
    let rights = &scene.state.db.rights;
    for round in 0..6 {
        scene.api.join(&scene.guest, scene.room).await;
        let mut taken = Vec::new();
        for _ in 0..rights.options().get_max_connections() {
            taken.push(rights.acquire().await.expect("a connection"));
        }
        let wanted = async {
            tokio::time::sleep(READING / 4).await;
            scene
                .api
                .call(
                    Method::POST,
                    "/voice/join",
                    &scene.guest,
                    elsewhere.target(),
                )
                .await
        };
        let readable = async {
            tokio::time::sleep(READING).await;
            drop(taken);
        };
        let (_, (status, answer), ()) =
            tokio::join!(scene.returns(&scene.guest, scene.room), wanted, readable);
        assert_eq!(status, StatusCode::OK, "round {round}: {answer}");
        let seat = scene.state.voice.get(scene.guest.id).expect("a seat");
        assert_eq!(seat.channel_id, elsewhere.channel_id, "round {round}");
    }
}

#[tokio::test]
async fn somebody_alone_in_a_room_made_on_demand_finds_it_again_after_a_cut() {
    let scene = Scene::with_relay(false).await;
    let guild_id = scene.room.guild_id;
    let generator = scene
        .api
        .voice_channel(&scene.owner, guild_id, "Créer un salon")
        .await;
    scene
        .api
        .done(
            Method::PATCH,
            &format!("/channels/{}", generator.channel_id),
            &scene.owner,
            json!({ "is_temp_voice_generator": true }),
        )
        .await;
    let gateway = scene.api.gateway(&scene.guest).await;
    let joined = scene.api.join(&scene.guest, generator).await;
    let channel_id = joined["channel_id"].snowflake().expect("a room");
    assert_ne!(channel_id, generator.channel_id);
    let own = Room {
        guild_id,
        channel_id,
    };
    let stands = async || {
        channels::get(&scene.state.db.pool, channel_id)
            .await
            .expect("a reading")
            .is_some()
    };
    scene.is_cut_off(gateway, &scene.guest).await;
    tokio::time::sleep(READING).await;
    assert!(stands().await, "the room waits for its owner");
    scene
        .comes_back(&scene.guest, own, own, "alone in a room of their own")
        .await;
    scene.leave(&scene.guest).await;
    assert!(within(PATIENCE, async || !stands().await).await);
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

#[tokio::test]
async fn somebody_who_waits_alone_in_a_call_comes_back_without_ringing_who_hung_up() {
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
    scene.leave(&scene.owner).await;
    scene.is_cut_off(gateway, &scene.guest).await;
    listening.overheard(READING).await;
    assert_eq!(scene.enters(&scene.guest, &back).await, StatusCode::OK);
    let events = listening.overheard(READING).await;
    assert!(events.iter().any(|(event, _)| event == "CALL_UPDATE"));
    assert!(events.iter().all(|(event, _)| event != "CALL_RINGING"));
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn a_right_withdrawn_during_a_cut_is_not_forgotten_when_it_is_given_back() {
    let scene = Scene::with_relay(false).await;
    let (room, guest) = (scene.room, &scene.guest);
    let nothing = Permissions::empty();
    for withdrawn in ["never", "unreadable", "read", "refused"] {
        let gateway = scene.api.gateway(guest).await;
        scene.api.join(guest, room).await;
        scene.is_cut_off(gateway, guest).await;
        let _back = scene.api.gateway(guest).await;
        match withdrawn {
            "never" => {
                read_again(&scene.state).await;
                scene.comes_back(guest, room, room, withdrawn).await;
            }
            "unreadable" => {
                scene.hide("channel_overwrites").await;
                read_again(&scene.state).await;
                scene.show("channel_overwrites").await;
                scene.comes_back(guest, room, room, withdrawn).await;
            }
            _ => {
                scene
                    .set_quietly(room, guest.id, nothing, Permissions::CONNECT)
                    .await;
                if withdrawn == "read" {
                    read_again(&scene.state).await;
                } else {
                    let (status, answer) = scene.returns(guest, room).await;
                    assert_eq!(status, StatusCode::FORBIDDEN, "{answer}");
                }
                scene.set_quietly(room, guest.id, nothing, nothing).await;
                scene.is_kept_out(guest, room, withdrawn).await;
            }
        }
        voice_state::leave(&scene.state, guest.id);
    }
}

#[tokio::test]
async fn a_second_device_neither_changes_nor_ends_the_seat_of_the_first() {
    const OP_VOICE_STATE_UPDATE: u64 = 4;
    let scene = Scene::with_relay(false).await;
    let _gateway = scene.api.gateway(&scene.guest).await;
    let phone = scene.phone().await;
    let mut remote = scene.api.gateway(&phone).await;
    scene.api.join(&scene.guest, scene.room).await;
    let agrees = json!({ "allow_voice_replay": true, "allow_stream_clips": true });
    let state = "/voice/state";
    let seat = || scene.state.voice.get(scene.guest.id).expect("a seat");
    scene
        .api
        .done(Method::PATCH, state, &scene.guest, agrees.clone())
        .await;
    for asked in [
        agrees,
        json!({ "whisper_targets": [] }),
        json!({ "priority_speaking": false }),
        json!({ "allow_voice_replay": false, "allow_stream_clips": true }),
    ] {
        let (status, answer) = scene
            .api
            .call(Method::PATCH, state, &phone, asked.clone())
            .await;
        assert_eq!(status, StatusCode::BAD_REQUEST, "{asked}: {answer}");
    }
    let (status, _) = scene
        .api
        .call(Method::POST, "/voice/leave", &phone, json!({}))
        .await;
    assert_eq!(status, StatusCode::BAD_REQUEST);
    let muted = json!({
        "guild_id": scene.room.guild_id, "channel_id": scene.room.channel_id,
        "self_mute": true, "self_deaf": true, "self_stream": false, "self_video": false
    });
    let nowhere = json!({
        "guild_id": null, "channel_id": null,
        "self_mute": false, "self_deaf": false, "self_stream": false, "self_video": false
    });
    for asked in [muted, nowhere] {
        remote.send(OP_VOICE_STATE_UPDATE, asked).await;
    }
    tokio::time::sleep(Duration::from_millis(400)).await;
    let flags = seat().flags();
    assert!(!flags.self_mute && !flags.self_deaf);
    let refuses = json!({ "allow_voice_replay": false });
    scene.api.done(Method::PATCH, state, &phone, refuses).await;
    scene.api.join(&phone, scene.room).await;
    scene
        .api
        .done(Method::POST, "/voice/leave", &phone, json!({}))
        .await;
    assert!(scene.state.voice.get(scene.guest.id).is_none());
}

#[tokio::test]
async fn moving_somebody_who_is_cut_off_says_so_and_leaves_their_way_back() {
    let scene = Scene::with_relay(false).await;
    let elsewhere = scene
        .api
        .voice_channel(&scene.owner, scene.room.guild_id, "Ailleurs")
        .await;
    let gateway = scene.api.gateway(&scene.guest).await;
    scene.api.join(&scene.guest, scene.room).await;
    scene.is_cut_off(gateway, &scene.guest).await;
    let path = format!(
        "/guilds/{}/voice-states/{}",
        scene.room.guild_id, scene.guest.id
    );
    let body = json!({ "channel_id": elsewhere.channel_id });
    let (status, answer) = scene
        .api
        .call(Method::PATCH, &path, &scene.owner, body.clone())
        .await;
    assert_eq!(
        (status, answer["code"].as_i64()),
        (StatusCode::BAD_REQUEST, Some(40_165)),
        "{answer}"
    );
    scene
        .comes_back(&scene.guest, scene.room, scene.room, "after the refusal")
        .await;
    scene.moves(&scene.guest, elsewhere).await;
    scene.disconnects(&scene.guest).await;
    let (status, answer) = scene
        .api
        .call(Method::PATCH, &path, &scene.owner, body)
        .await;
    assert_eq!(status, StatusCode::BAD_REQUEST, "{answer}");
    assert_ne!(answer["code"].as_i64(), Some(40_165), "{answer}");
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn two_settings_of_a_channel_changed_at_the_same_moment_are_both_kept() {
    let scene = Scene::with_relay(false).await;
    let path = format!("/channels/{}", scene.room.channel_id);
    for round in 1..=25_u32 {
        let sealed = round % 2 == 1;
        let (first, second) = tokio::join!(
            scene.api.done(
                Method::PATCH,
                &path,
                &scene.owner,
                json!({ "voice_encrypted": sealed })
            ),
            scene.api.done(
                Method::PATCH,
                &path,
                &scene.owner,
                json!({ "user_limit": round })
            ),
        );
        let stored = rcord_db::repos::channels::get(&scene.state.db.pool, scene.room.channel_id)
            .await
            .expect("a reading")
            .expect("a channel");
        assert_eq!(
            (stored.voice_encrypted, stored.user_limit),
            (sealed, round),
            "{first} {second}"
        );
    }
}

#[tokio::test]
async fn a_room_turned_into_a_creator_during_a_cut_makes_no_room_for_a_device_that_comes_back() {
    let scene = Scene::with_relay(false).await;
    let room = scene.room;
    let gateway = scene.api.gateway(&scene.guest).await;
    scene.api.join(&scene.guest, room).await;
    scene.is_cut_off(gateway, &scene.guest).await;
    let path = format!("/channels/{}", room.channel_id);
    let creator = json!({ "is_temp_voice_generator": true });
    scene
        .api
        .done(Method::PATCH, &path, &scene.owner, creator)
        .await;
    let rooms = async || {
        channels::list_guild(&scene.state.db.pool, room.guild_id)
            .await
            .expect("a reading")
            .len()
    };
    let before = rooms().await;
    scene
        .is_kept_out(&scene.guest, room, "the place is not a room any more")
        .await;
    assert_eq!(rooms().await, before);
    let joined = scene.api.join(&scene.guest, room).await;
    assert_ne!(joined["channel_id"].snowflake(), Some(room.channel_id));
    assert_eq!(rooms().await, before + 1, "a click still makes one");
}

#[tokio::test]
async fn after_a_restart_a_device_comes_back_to_the_room_as_it_is_now() {
    let mut scene = Scene::with_relay(false).await;
    let room = scene.room;
    let path = format!("/channels/{}", room.channel_id);
    let mut capable = room.target();
    capable["encrypts_media"] = json!(true);
    for (entry, returns) in [(room.target(), false), (capable, true)] {
        let clear = json!({ "voice_encrypted": false });
        scene
            .api
            .done(Method::PATCH, &path, &scene.owner, clear)
            .await;
        scene
            .api
            .done(Method::POST, "/voice/join", &scene.guest, entry.clone())
            .await;
        scene.restarts().await;
        let sealed = json!({ "voice_encrypted": true });
        scene
            .api
            .done(Method::PATCH, &path, &scene.owner, sealed)
            .await;
        let mut again = entry;
        again["returning"] = json!(true);
        let (status, answer) = scene
            .api
            .call(Method::POST, "/voice/join", &scene.guest, again)
            .await;
        if returns {
            assert_eq!(status, StatusCode::OK, "{answer}");
            assert_eq!(answer["encrypted"], true, "{answer}");
            scene.leave(&scene.guest).await;
        } else {
            assert_eq!(answer["code"], VOICE_ENCRYPTION_REQUIRED_CODE, "{answer}");
            assert!(scene.state.voice.get(scene.guest.id).is_none());
        }
    }

    let clear = json!({ "voice_encrypted": false });
    scene
        .api
        .done(Method::PATCH, &path, &scene.owner, clear)
        .await;
    scene.api.join(&scene.guest, room).await;
    scene.restarts().await;
    let creator = json!({ "is_temp_voice_generator": true });
    scene
        .api
        .done(Method::PATCH, &path, &scene.owner, creator)
        .await;
    let rooms = async || {
        channels::list_guild(&scene.state.db.pool, room.guild_id)
            .await
            .expect("a reading")
            .len()
    };
    let before = rooms().await;
    scene
        .is_kept_out(&scene.guest, room, "the room became a creator")
        .await;
    assert_eq!(rooms().await, before);
}

#[tokio::test]
async fn a_backup_put_back_seats_nobody_again() {
    let files = std::env::temp_dir().join(format!("rcord-e2e-places-{}", std::process::id()));
    std::fs::create_dir_all(files.join("attachments")).expect("a folder");
    let address = |name: &str| {
        let file = files.join(name).to_string_lossy().replace('\\', "/");
        format!("sqlite://{file}?mode=rwc")
    };
    let scene = Scene::stored_in(false, Some(address("rcord.db"))).await;
    scene.api.join(&scene.guest, scene.room).await;
    assert!(within(PATIENCE, async || scene.written(&scene.guest).await).await);
    let mut config = scene.state.config.clone();
    config.data_dir = files.clone();
    config.attachment_dir = files.join("attachments");
    let backup = maintenance::backup(&scene.state.db.pool, &config)
        .await
        .expect("a backup");
    let directory = std::path::PathBuf::from(backup.directory);
    std::fs::copy(directory.join("rcord.db"), files.join("temoin.db")).expect("a copy");
    let kept = async |name: &str| {
        let db = Db::connect(&address(name)).await.expect("a database");
        let places = stored_places::all(&db.pool).await.expect("the places");
        db.pool.close().await;
        db.rights.close().await;
        places.len()
    };
    assert_eq!(kept("temoin.db").await, 1, "the backup holds the place");
    config.database_url = address("remise.db");
    maintenance::restore(&config, &directory)
        .await
        .expect("the backup put back");
    assert_eq!(kept("remise.db").await, 0);
    drop(scene);
    let _ = std::fs::remove_dir_all(&files);
}
