use crate::common::{connect_async, GatewaySocket};
use crate::e2e_j62a_voice_mls::{
    connect_as, expected, id_of, next_frame, rejection, settle, spawn_server, spawn_server_with,
    Account, Guild, Peer, TestServer,
};
use rcord_mls::frames::{open, seal, Media};
use rcord_mls::{SenderKey, Session, GROUP_MEMBERS_MAX};
use rcord_proto::ids::Snowflake;
use rcord_proto::voice::{is_sealed_frame, SfuCommand, SfuReply, VoiceMode, VoiceTarget};
use rcord_server::gateway::voice_rights;
use rcord_server::gateway::voice_state::{SeatRights, Settled};
use rcord_voice::client::SfuClient;
use rcord_voice::engine::Engine;
use reqwest::{Method, StatusCode};
use serde_json::{json, Value};
use std::net::SocketAddr;
use std::time::{Duration, Instant};
use tokio::net::{TcpListener, UdpSocket};
use tokio_tungstenite::tungstenite::Message;

const SECRET: &str = "j62b-voice-control-secret-of-the-test-suite";
const OP_KEY_PACKAGE: u64 = 17;
pub(crate) const OP_WITHDRAW: u64 = 21;
const OP_VOICE_STATE: u64 = 4;
const VIEW_CONNECT_SPEAK: u64 = 1 | 1 << 3 | 1 << 4;
pub(crate) const NEEDS_ENCRYPTION: u64 = 40_162;
const GROUP_IS_FULL: u64 = 40_163;
const MEDIA_TIMEOUT: Duration = Duration::from_secs(20);
pub(crate) const CLEAR_OPUS: [u8; 9] = [0xF8, 0x01, 0x23, 0x45, 0x67, 0x89, 0xAB, 0xCD, 0xEF];

async fn spawn_sfu() -> SocketAddr {
    let media = UdpSocket::bind("127.0.0.1:0").await.expect("media socket");
    let candidate = media.local_addr().expect("media address");
    let control = TcpListener::bind("127.0.0.1:0")
        .await
        .expect("control socket");
    let address = control.local_addr().expect("control address");
    tokio::spawn(rcord_voice::sfu::serve(
        media,
        control,
        Engine::new(SECRET, candidate),
        SECRET.to_owned(),
    ));
    address
}

async fn spawn_with_sfu(label: &str) -> (TestServer, SocketAddr) {
    let control = spawn_sfu().await;
    let server = spawn_server_with(label, |config| {
        config.voice_control_addr = Some(control.to_string());
        config.voice_token_secret = SECRET.into();
    })
    .await;
    (server, control)
}

struct Phone {
    client: SfuClient,
    socket: UdpSocket,
}

impl Phone {
    async fn bind(user_id: Snowflake) -> Self {
        let socket = UdpSocket::bind("127.0.0.1:0").await.expect("client socket");
        let local = socket.local_addr().expect("client address");
        Self {
            client: SfuClient::new(user_id, local, Instant::now()),
            socket,
        }
    }

    fn service(&mut self) {
        let mut buffer = [0_u8; 2_048];
        loop {
            let now = Instant::now();
            if self.client.next_timeout() <= now {
                self.client.timeout(now);
            }
            let socket = &self.socket;
            self.client.drain(&mut |destination, payload| {
                let _ = socket.try_send_to(payload, destination);
            });
            match self.socket.try_recv_from(&mut buffer) {
                Ok((length, source)) => {
                    self.client
                        .handle(Instant::now(), source, &buffer[..length]);
                }
                Err(_) => return,
            }
        }
    }
}

async fn serve_phones(
    phones: &mut [&mut Phone],
    limit: Duration,
    until: impl Fn(&[&mut Phone]) -> bool,
) -> bool {
    let deadline = Instant::now() + limit;
    while Instant::now() < deadline {
        for phone in phones.iter_mut() {
            phone.service();
        }
        if until(phones) {
            return true;
        }
        tokio::time::sleep(Duration::from_millis(2)).await;
    }
    until(phones)
}

async fn speak(phones: &mut [&mut Phone], speaker: usize, frame: &[u8]) {
    phones[speaker].client.send_frame(Instant::now(), frame);
    serve_phones(phones, Duration::from_millis(60), |_| false).await;
}

async fn call_up(
    server: &TestServer,
    account: &Account,
    ticket: &Value,
    others: &[Snowflake],
) -> Phone {
    let mut phone = Phone::bind(account.id).await;
    let (sdp, subscriptions) = phone.client.offer(others).expect("offer");
    let (status, answer) = server
        .post(
            "/voice/sfu",
            account,
            json!({
                "token": ticket["token"],
                "sdp": sdp,
                "subscriptions": serde_json::to_value(&subscriptions).expect("subscriptions"),
            }),
        )
        .await;
    assert_eq!(status, StatusCode::OK, "{answer}");
    assert!(phone
        .client
        .accept(answer["sdp"].as_str().expect("answer sdp")));
    assert!(
        serve_phones(&mut [&mut phone], MEDIA_TIMEOUT, |phones| phones[0]
            .client
            .connected())
        .await
    );
    phone
}

pub(crate) fn seats(guild: &Guild, channel: Snowflake, encrypts: bool) -> Value {
    json!({
        "guild_id": guild.id.to_string(),
        "channel_id": channel.to_string(),
        "encrypts_media": encrypts,
    })
}

impl TestServer {
    pub(crate) async fn patch(
        &self,
        path: &str,
        account: &Account,
        body: Value,
    ) -> (StatusCode, Value) {
        self.call(Method::PATCH, path, Some(&account.token), Some(body))
            .await
    }

    pub(crate) async fn encrypt(&self, owner: &Account, channel: Snowflake, on: bool) {
        let (status, changed) = self
            .patch(
                &format!("/channels/{channel}"),
                owner,
                json!({ "voice_encrypted": on }),
            )
            .await;
        assert_eq!(status, StatusCode::OK, "{changed}");
        assert_eq!(changed["voice_encrypted"] == true, on, "{changed}");
    }

    async fn channel(&self, owner: &Account, guild: &Guild, body: Value) -> Snowflake {
        let (status, created) = self
            .post(&format!("/guilds/{}/channels", guild.id), owner, body)
            .await;
        assert_eq!(status, StatusCode::OK, "{created}");
        id_of(&created["id"])
    }

    pub(crate) async fn enter(
        &self,
        account: &Account,
        guild: &Guild,
        channel: Snowflake,
    ) -> Value {
        let (status, joined) = self
            .post("/voice/join", account, seats(guild, channel, true))
            .await;
        assert_eq!(status, StatusCode::OK, "{joined}");
        joined
    }
}

pub(crate) fn keys(peer: &Peer) -> Vec<SenderKey> {
    peer.session
        .as_ref()
        .and_then(Session::sender_keys)
        .unwrap_or_default()
}

pub(crate) fn sealed_by(peer: &Peer, counter: u32, words: &[u8]) -> Vec<u8> {
    let session = peer.session.as_ref().expect("a session");
    let own = session.own_leaf().expect("a leaf");
    let sender = keys(peer)
        .into_iter()
        .find(|sender| sender.leaf == own)
        .expect("an own key");
    seal(
        &sender,
        session.epoch().expect("an epoch"),
        Media::Voice,
        counter,
        words,
        &[],
    )
}

pub(crate) fn heard_with(known: &[SenderKey], frame: Option<&[u8]>) -> Option<Vec<u8>> {
    let frame = frame?;
    known
        .iter()
        .find_map(|sender| open(sender, Media::Voice, frame))
}

#[tokio::test]
async fn the_setting_belongs_to_those_who_manage_channels_and_to_voice_channels_only() {
    let server = spawn_server("reglage").await;
    let alice = server.register("alice_regl62b").await;
    let bob = server.register("bob_regl62b").await;
    let guild = server.guild(&alice, &[&bob]).await;
    let mut watching = connect_as(&server, &bob).await;
    let path = format!("/channels/{}", guild.lobby);
    let (status, refused) = server
        .patch(&path, &bob, json!({ "voice_encrypted": true }))
        .await;
    assert_eq!(status, StatusCode::FORBIDDEN, "{refused}");
    server.encrypt(&alice, guild.lobby, true).await;
    loop {
        let frame = next_frame(&mut watching, MEDIA_TIMEOUT)
            .await
            .expect("the change reaches the members");
        if frame["t"] == "CHANNEL_UPDATE" {
            assert_eq!(frame["d"]["voice_encrypted"], true, "{frame}");
            break;
        }
    }
    let (status, renamed) = server
        .patch(&path, &alice, json!({ "name": "Vocal chiffré" }))
        .await;
    assert_eq!(status, StatusCode::OK, "{renamed}");
    let (_, listed) = server
        .call(
            Method::GET,
            &format!("/guilds/{}/channels", guild.id),
            Some(&bob.token),
            None,
        )
        .await;
    let encrypted: Vec<Snowflake> = listed
        .as_array()
        .expect("channels")
        .iter()
        .filter(|channel| channel["voice_encrypted"] == true)
        .map(|channel| id_of(&channel["id"]))
        .collect();
    assert_eq!(encrypted, [guild.lobby]);
    for kind in ["text", "stage"] {
        let channel = server
            .channel(&alice, &guild, json!({ "name": "autre", "kind": kind }))
            .await;
        let (status, refused) = server
            .patch(
                &format!("/channels/{channel}"),
                &alice,
                json!({ "voice_encrypted": true }),
            )
            .await;
        assert_eq!(status, StatusCode::BAD_REQUEST, "{kind}: {refused}");
    }
    server.cleanup().await;
}

#[tokio::test]
async fn the_channel_a_generator_opens_keeps_its_encryption() {
    let server = spawn_server("generateur").await;
    let alice = server.register("alice_gen62b").await;
    let guild = server.guild(&alice, &[]).await;
    let (status, changed) = server
        .patch(
            &format!("/channels/{}", guild.lobby),
            &alice,
            json!({ "is_temp_voice_generator": true, "voice_encrypted": true }),
        )
        .await;
    assert_eq!(status, StatusCode::OK, "{changed}");
    let _socket = connect_as(&server, &alice).await;
    let joined = server.enter(&alice, &guild, guild.lobby).await;
    assert_ne!(id_of(&joined["channel_id"]), guild.lobby);
    assert_eq!(joined["encrypted"], true, "{joined}");
    server.cleanup().await;
}

#[tokio::test]
async fn a_device_that_cannot_encrypt_is_refused_by_an_encrypted_call_and_never_moved_into_it() {
    let server = spawn_server("incapable").await;
    let alice = server.register("alice_inc62b").await;
    let bob = server.register("bob_inc62b").await;
    let guild = server.guild(&alice, &[&bob]).await;
    let open_room = server
        .channel(&alice, &guild, json!({ "name": "clair", "kind": "voice" }))
        .await;
    server.encrypt(&alice, guild.lobby, true).await;
    let _sockets = (
        connect_as(&server, &alice).await,
        connect_as(&server, &bob).await,
    );
    for body in [
        json!({ "guild_id": guild.id.to_string(), "channel_id": guild.lobby.to_string() }),
        seats(&guild, guild.lobby, false),
    ] {
        let (status, refused) = server.post("/voice/join", &bob, body).await;
        assert!(status.is_client_error(), "{status} {refused}");
        assert_eq!(refused["code"], NEEDS_ENCRYPTION, "{refused}");
        assert!(server.state.voice.get(bob.id).is_none());
    }
    let (status, joined) = server
        .post("/voice/join", &bob, seats(&guild, open_room, false))
        .await;
    assert_eq!(status, StatusCode::OK, "{joined}");
    assert_ne!(joined["encrypted"], true, "{joined}");
    let (status, refused) = server
        .patch(
            &format!("/guilds/{}/voice-states/{}", guild.id, bob.id),
            &alice,
            json!({ "channel_id": guild.lobby.to_string() }),
        )
        .await;
    assert!(status.is_client_error(), "{status} {refused}");
    assert_eq!(refused["code"], NEEDS_ENCRYPTION, "{refused}");
    let seat = server.state.voice.get(bob.id).expect("the seat is kept");
    assert_eq!(seat.channel_id, open_room);
    server.cleanup().await;
}

#[tokio::test]
async fn the_choice_waits_for_the_next_call_in_both_directions() {
    let server = spawn_server("suivant").await;
    let alice = server.register("alice_suiv62b").await;
    let bob = server.register("bob_suiv62b").await;
    let guild = server.guild(&alice, &[&bob]).await;
    let _sockets = (
        connect_as(&server, &alice).await,
        connect_as(&server, &bob).await,
    );
    for wanted in [true, false] {
        server.encrypt(&alice, guild.lobby, !wanted).await;
        assert_eq!(
            server.enter(&alice, &guild, guild.lobby).await["encrypted"] == true,
            !wanted
        );
        server.encrypt(&alice, guild.lobby, wanted).await;
        assert_eq!(
            server.enter(&bob, &guild, guild.lobby).await["encrypted"] == true,
            !wanted,
            "the call in progress keeps its state"
        );
        server.leave(&alice).await;
        assert_eq!(
            server.enter(&alice, &guild, guild.lobby).await["encrypted"] == true,
            !wanted,
            "whoever comes back finds the same call"
        );
        for account in [&alice, &bob] {
            server.leave(account).await;
        }
        assert_eq!(
            server.enter(&bob, &guild, guild.lobby).await["encrypted"] == true,
            wanted,
            "the next call takes the new choice"
        );
        server.leave(&bob).await;
    }
    server.cleanup().await;
}

#[tokio::test]
async fn an_encrypted_call_holds_sixty_four_people_and_says_so_to_the_next_one() {
    let server = spawn_server("complet").await;
    let alice = server.register("alice_plein62b").await;
    let guild = server.guild(&alice, &[]).await;
    server.encrypt(&alice, guild.lobby, true).await;
    let _socket = connect_as(&server, &alice).await;
    let target = VoiceTarget::Guild {
        guild_id: guild.id,
        channel_id: guild.lobby,
    };
    let rights = SeatRights {
        encrypted: true,
        ..SeatRights::default()
    };
    for person in 1..=GROUP_MEMBERS_MAX as u64 {
        let person = Snowflake::from_u64(person);
        let claim = server
            .state
            .voice
            .claim(person, target, false, None, None, true);
        let settled = server
            .state
            .voice
            .settle(claim, u64::MAX, &rights, VoiceMode::P2p);
        assert!(matches!(settled, Settled::Seated(_)), "{person}");
    }
    let (status, refused) = server
        .post("/voice/join", &alice, seats(&guild, guild.lobby, true))
        .await;
    assert!(status.is_client_error(), "{status} {refused}");
    assert_eq!(refused["code"], GROUP_IS_FULL, "{refused}");
    server.cleanup().await;
}

#[tokio::test]
async fn a_private_call_follows_the_choice_of_its_conversation() {
    let server = spawn_server("prive").await;
    let alice = server.register("alice_mp62b").await;
    let bob = server.register("bob_mp62b").await;
    let carol = server.register("carol_mp62b").await;
    let (status, asked) = server
        .post("/friends", &alice, json!({ "user_id": bob.id }))
        .await;
    assert_eq!(status, StatusCode::OK, "{asked}");
    let (status, friends) = server.put(&format!("/friends/{}", alice.id), &bob).await;
    assert_eq!(status, StatusCode::OK, "{friends}");
    let (status, dm) = server
        .post(
            "/dms",
            &alice,
            json!({ "recipient_ids": [bob.id.to_string()] }),
        )
        .await;
    assert_eq!(status, StatusCode::OK, "{dm}");
    let dm_id = id_of(&dm["id"]);
    let path = format!("/dms/{dm_id}");
    let mut b_socket = connect_as(&server, &bob).await;
    let _a_socket = connect_as(&server, &alice).await;
    let choice = json!({ "call_encrypted": true });
    let (status, refused) = server.patch(&path, &carol, choice.clone()).await;
    assert_eq!(status, StatusCode::NOT_FOUND, "{refused}");
    let (status, chosen) = server.patch(&path, &alice, choice).await;
    assert_eq!(status, StatusCode::OK, "{chosen}");
    assert_eq!(chosen["call_encrypted"], true, "{chosen}");
    loop {
        let frame = next_frame(&mut b_socket, MEDIA_TIMEOUT)
            .await
            .expect("the other person learns the choice");
        if frame["t"] == "DM_UPDATE" {
            assert_eq!(frame["d"]["call_encrypted"], true, "{frame}");
            break;
        }
    }
    let place = json!({ "dm_id": dm_id.to_string() });
    let (status, refused) = server.post("/voice/join", &bob, place).await;
    assert!(status.is_client_error(), "{status} {refused}");
    assert_eq!(refused["code"], NEEDS_ENCRYPTION, "{refused}");
    let place = json!({ "dm_id": dm_id.to_string(), "encrypts_media": true });
    let (status, joined) = server.post("/voice/join", &bob, place).await;
    assert_eq!(status, StatusCode::OK, "{joined}");
    assert_eq!(joined["encrypted"], true, "{joined}");
    let (status, notes) = server.post("/dms/@me", &alice, json!({})).await;
    if status.is_success() {
        let (status, refused) = server
            .patch(
                &format!("/dms/{}", id_of(&notes["id"])),
                &alice,
                json!({ "call_encrypted": true }),
            )
            .await;
        assert_eq!(status, StatusCode::BAD_REQUEST, "{refused}");
    }
    server.cleanup().await;
}

#[tokio::test]
async fn a_screen_shared_in_an_encrypted_call_leaves_no_picture_on_the_server() {
    let server = spawn_server("apercu").await;
    let alice = server.register("alice_apercu62b").await;
    let guild = server.guild(&alice, &[]).await;
    let _socket = connect_as(&server, &alice).await;
    let publish = async || {
        reqwest::Client::new()
            .post(format!("{}/api/v1/voice/stream-preview", server.http))
            .bearer_auth(&alice.token)
            .body([vec![0xFF, 0xD8, 0xFF, 0xE0], vec![7; 500]].concat())
            .send()
            .await
            .expect("preview upload")
            .status()
    };
    for (encrypted, answer) in [(true, StatusCode::BAD_REQUEST), (false, StatusCode::OK)] {
        server.encrypt(&alice, guild.lobby, encrypted).await;
        server.enter(&alice, &guild, guild.lobby).await;
        let (status, body) = server
            .patch("/voice/state", &alice, json!({ "self_stream": true }))
            .await;
        assert_eq!(status, StatusCode::OK, "{body}");
        server.encrypt(&alice, guild.lobby, !encrypted).await;
        assert_eq!(publish().await, answer);
        assert_eq!(server.state.previews.is_empty(), encrypted);
        server.leave(&alice).await;
    }
    server.cleanup().await;
}

struct Scene {
    server: TestServer,
    control: SocketAddr,
    guild: Guild,
    accounts: Vec<Account>,
    peers: Vec<Peer>,
    phones: Vec<Phone>,
}

async fn three_in_an_encrypted_call(label: &str) -> Scene {
    let (server, control) = spawn_with_sfu(label).await;
    let mut accounts = Vec::new();
    for name in ["alice", "bob", "carol"] {
        accounts.push(server.register(&format!("{name}_{label}")).await);
    }
    let guild = server
        .guild(&accounts[0], &accounts[1..].iter().collect::<Vec<_>>())
        .await;
    server.encrypt(&accounts[0], guild.lobby, true).await;
    let everyone = expected(&accounts.iter().collect::<Vec<_>>());
    let mut peers = Vec::new();
    let mut tickets = Vec::new();
    for account in &accounts {
        let mut peer = Peer::new(&server, account, guild.lobby).await;
        peer.roster.clone_from(&everyone);
        let joined = server.enter(account, &guild, guild.lobby).await;
        assert_eq!(joined["mode"], "sfu", "{joined}");
        assert_eq!(joined["encrypted"], true, "{joined}");
        peer.publish().await;
        peers.push(peer);
        tickets.push(joined);
    }
    let mut seated: Vec<&mut Peer> = peers.iter_mut().collect();
    settle(&server, guild.lobby, &mut seated, &everyone).await;
    let mut phones = Vec::new();
    for (account, ticket) in accounts.iter().zip(&tickets) {
        let others: Vec<Snowflake> = accounts
            .iter()
            .map(|other| other.id)
            .filter(|other| *other != account.id)
            .collect();
        phones.push(call_up(&server, account, ticket, &others).await);
    }
    Scene {
        server,
        control,
        guild,
        accounts,
        peers,
        phones,
    }
}

async fn dropped_from(control: SocketAddr, user_id: Snowflake) -> u64 {
    let reply = rcord_voice::sfu::request(control, SECRET, &SfuCommand::Status, MEDIA_TIMEOUT)
        .await
        .expect("sfu status");
    let SfuReply::Status { participants, .. } = reply else {
        panic!("expected a status");
    };
    participants
        .iter()
        .find(|participant| participant.user_id == user_id)
        .map(|participant| participant.frames_dropped)
        .expect("a participant")
}

#[tokio::test]
async fn frames_cross_the_relay_sealed_and_whoever_left_neither_receives_nor_reads_them() {
    let Scene {
        server,
        control,
        guild,
        accounts,
        mut peers,
        mut phones,
    } = three_in_an_encrypted_call("depart62b").await;
    let [alice, bob, carol]: [Account; 3] = accounts.try_into().ok().expect("three accounts");
    let from_alice = |phone: &Phone| phone.client.last_payload_from(alice.id).map(<[u8]>::to_vec);
    let mut open_line: Vec<&mut Phone> = phones.iter_mut().collect();
    for _ in 0..5 {
        speak(&mut open_line, 0, &CLEAR_OPUS).await;
    }
    for listener in [1, 2] {
        assert_eq!(open_line[listener].client.frames_from(alice.id), 0);
    }
    assert!(dropped_from(control, alice.id).await >= 5);

    for counter in 0..5 {
        let frame = sealed_by(&peers[0], counter, b"avant le depart");
        assert!(is_sealed_frame(&frame));
        speak(&mut open_line, 0, &frame).await;
    }
    for listener in [1, 2] {
        let received = from_alice(open_line[listener]);
        assert_eq!(
            heard_with(&keys(&peers[listener]), received.as_deref()).as_deref(),
            Some(b"avant le depart".as_slice())
        );
    }

    let mut gone = peers.pop().expect("carol");
    let known = keys(&gone);
    server.leave(&carol).await;
    let left_at = Instant::now();
    let remaining = expected(&[&alice, &bob]);
    let mut seated: Vec<&mut Peer> = peers.iter_mut().collect();
    settle(&server, guild.lobby, &mut seated, &remaining).await;
    println!(
        "next epoch {} ms after a departure",
        left_at.elapsed().as_millis()
    );
    let before = open_line[2].client.frames_from(alice.id);
    for counter in 0..5 {
        let frame = sealed_by(&peers[0], counter, b"apres le depart");
        assert_eq!(heard_with(&known, Some(&frame)), None);
        speak(&mut open_line, 0, &frame).await;
    }
    assert_eq!(open_line[2].client.frames_from(alice.id), before);
    let received = from_alice(open_line[1]);
    assert_eq!(
        heard_with(&keys(&peers[1]), received.as_deref()).as_deref(),
        Some(b"apres le depart".as_slice())
    );
    gone.overhear(&peers[0]);
    gone.overhear(&peers[1]);
    let last = sealed_by(&peers[0], 9, b"apres le depart");
    assert_eq!(heard_with(&keys(&gone), Some(&last)), None);
    server.cleanup().await;
}

#[tokio::test]
async fn a_suspended_seat_leaves_the_group_and_its_frames_go_nowhere_until_the_return() {
    let Scene {
        server,
        guild,
        accounts,
        mut peers,
        mut phones,
        ..
    } = three_in_an_encrypted_call("suspendu62b").await;
    let [alice, bob, carol]: [Account; 3] = accounts.try_into().ok().expect("three accounts");
    let everyone = expected(&[&alice, &bob, &carol]);
    let known = keys(&peers[2]);
    let rename = async |from: &str, to: &str| {
        sqlx::query(&format!("ALTER TABLE {from} RENAME TO {to}"))
            .execute(&server.state.db.pool)
            .await
            .expect("a renamed table");
    };
    rename("guild_member_sanctions", "sanctions_away").await;
    voice_rights::suspend_person(&server.state, carol.id);
    let (seated, away) = peers.split_at_mut(2);
    let mut seated: Vec<&mut Peer> = seated.iter_mut().collect();
    settle(
        &server,
        guild.lobby,
        &mut seated,
        &expected(&[&alice, &bob]),
    )
    .await;
    let mut line: Vec<&mut Phone> = phones.iter_mut().collect();
    let heard = line[0].client.frames_from(carol.id);
    let received = line[2].client.frames_from(alice.id);
    let last = sealed_by(&away[0], 4, b"toujours la");
    for counter in 0..5 {
        speak(&mut line, 2, &last).await;
        let words = sealed_by(seated[0], counter, b"sans elle");
        assert_eq!(heard_with(&known, Some(&words)), None);
        speak(&mut line, 0, &words).await;
    }
    assert_eq!(line[0].client.frames_from(carol.id), heard);
    assert_eq!(line[2].client.frames_from(alice.id), received);
    assert_eq!(heard_with(&keys(seated[0]), Some(&last)), None);

    rename("sanctions_away", "guild_member_sanctions").await;
    server.enter(&carol, &guild, guild.lobby).await;
    away[0].publish().await;
    let mut all: Vec<&mut Peer> = peers.iter_mut().collect();
    settle(&server, guild.lobby, &mut all, &everyone).await;
    let back = sealed_by(all[2], 0, b"de retour");
    assert_eq!(heard_with(&known, Some(&back)), None);
    assert_eq!(
        heard_with(&keys(all[0]), Some(&back)).as_deref(),
        Some(b"de retour".as_slice())
    );
    server.cleanup().await;
}

#[tokio::test]
async fn a_stopped_module_tells_the_server_and_the_others_agree_without_it() {
    let server = spawn_server("arrete").await;
    let alice = server.register("alice_arr62b").await;
    let bob = server.register("bob_arr62b").await;
    let carol = server.register("carol_arr62b").await;
    let guild = server.guild(&alice, &[&bob, &carol]).await;
    server.encrypt(&alice, guild.lobby, true).await;
    let everyone = expected(&[&alice, &bob, &carol]);
    let mut peers = Vec::new();
    for account in [&alice, &bob, &carol] {
        let mut peer = Peer::new(&server, account, guild.lobby).await;
        peer.roster.clone_from(&everyone);
        server.enter(account, &guild, guild.lobby).await;
        peer.publish().await;
        peers.push(peer);
    }
    let mut all: Vec<&mut Peer> = peers.iter_mut().collect();
    settle(&server, guild.lobby, &mut all, &everyone).await;
    let known = keys(&peers[2]);
    peers[2].send(OP_WITHDRAW, json!({})).await;
    let (seated, stopped) = peers.split_at_mut(2);
    let mut seated: Vec<&mut Peer> = seated.iter_mut().collect();
    let two = expected(&[&alice, &bob]);
    settle(&server, guild.lobby, &mut seated, &two).await;
    assert!(server.state.voice.get(carol.id).is_some(), "the seat stays");
    let words = sealed_by(seated[0], 0, b"sans module");
    assert_eq!(heard_with(&known, Some(&words)), None);
    assert!(heard_with(&keys(seated[1]), Some(&words)).is_some());
    stopped[0].publish().await;
    let mut all: Vec<&mut Peer> = peers.iter_mut().collect();
    settle(&server, guild.lobby, &mut all, &everyone).await;
    for _ in 0..rcord_server::gateway::voice_mls::HANDSHAKE_LIMIT {
        peers[2].send(OP_WITHDRAW, json!({})).await;
    }
    peers[2].send(OP_WITHDRAW, json!({})).await;
    let refused = rejection(&mut peers[2]).await;
    assert_eq!(refused["op"], OP_WITHDRAW, "{refused}");
    assert_eq!(refused["reason"], "rate_limited", "{refused}");
    server.cleanup().await;
}

#[tokio::test]
async fn after_a_restart_nobody_absent_holds_a_key_of_the_new_group() {
    let mut database = String::new();
    let first = spawn_server_with("avant", |config| {
        let file = config.data_dir.join("rcord.sqlite");
        config.database_url = format!("sqlite://{}?mode=rwc", file.display()).replace('\\', "/");
        database.clone_from(&config.database_url);
    })
    .await;
    let alice = first.register("alice_redem62b").await;
    let bob = first.register("bob_redem62b").await;
    let carol = first.register("carol_redem62b").await;
    let guild = first.guild(&alice, &[&bob, &carol]).await;
    first.encrypt(&alice, guild.lobby, true).await;
    let everyone = expected(&[&alice, &bob, &carol]);
    let mut peers = Vec::new();
    for account in [&alice, &bob, &carol] {
        let mut peer = Peer::new(&first, account, guild.lobby).await;
        peer.roster.clone_from(&everyone);
        first.enter(account, &guild, guild.lobby).await;
        peer.publish().await;
        peers.push(peer);
    }
    let mut all: Vec<&mut Peer> = peers.iter_mut().collect();
    settle(&first, guild.lobby, &mut all, &everyone).await;
    let mut absent = peers.pop().expect("carol");
    let known: Vec<SenderKey> = peers.iter().chain([&absent]).flat_map(keys).collect();
    let old = sealed_by(&peers[0], 3, b"avant le redemarrage");
    drop(peers);

    let second =
        spawn_server_with("apres", |config| config.database_url.clone_from(&database)).await;
    let two = expected(&[&alice, &bob]);
    let mut back = Vec::new();
    for account in [&alice, &bob] {
        let mut peer = Peer::new(&second, account, guild.lobby).await;
        peer.roster.clone_from(&two);
        let joined = second.enter(account, &guild, guild.lobby).await;
        assert_eq!(joined["encrypted"], true, "the choice survives: {joined}");
        peer.publish().await;
        back.push(peer);
    }
    let mut all: Vec<&mut Peer> = back.iter_mut().collect();
    settle(&second, guild.lobby, &mut all, &two).await;
    let words = sealed_by(&back[0], 3, b"apres le redemarrage");
    assert_eq!(heard_with(&known, Some(&words)), None);
    assert_eq!(heard_with(&keys(&back[1]), Some(&old)), None);
    absent.overhear(&back[0]);
    absent.overhear(&back[1]);
    assert_eq!(heard_with(&keys(&absent), Some(&words)), None);
    assert_eq!(
        heard_with(&keys(&back[1]), Some(&words)).as_deref(),
        Some(b"apres le redemarrage".as_slice())
    );
    first.state.db.pool.close().await;
    second.state.db.pool.close().await;
    first.cleanup().await;
    second.cleanup().await;
}

#[tokio::test]
async fn a_choice_changed_while_everybody_comes_back_from_a_restart_never_splits_the_call() {
    let mut database = String::new();
    let first = spawn_server_with("choix_avant", |config| {
        let file = config.data_dir.join("rcord.sqlite");
        config.database_url = format!("sqlite://{}?mode=rwc", file.display()).replace('\\', "/");
        database.clone_from(&config.database_url);
    })
    .await;
    let alice = first.register("alice_choix62b").await;
    let bob = first.register("bob_choix62b").await;
    let carol = first.register("carol_choix62b").await;
    let guild = first.guild(&alice, &[&bob, &carol]).await;
    for before in [true, false] {
        first.encrypt(&alice, guild.lobby, before).await;
        for account in [&alice, &bob] {
            first.enter(account, &guild, guild.lobby).await;
        }
        rcord_server::gateway::voice_places::wind_down(&first.state).await;
        let second = spawn_server_with("choix_apres", |config| {
            config.database_url.clone_from(&database)
        })
        .await;
        let _sockets = (
            connect_as(&second, &alice).await,
            connect_as(&second, &bob).await,
            connect_as(&second, &carol).await,
        );
        let come_back = |account| {
            let mut body = seats(&guild, guild.lobby, true);
            body["returning"] = json!(true);
            second.post("/voice/join", account, body)
        };
        let (left, (), right) = tokio::join!(
            come_back(&alice),
            second.encrypt(&alice, guild.lobby, !before),
            come_back(&bob),
        );
        for (status, joined) in [&left, &right] {
            assert_eq!(*status, StatusCode::OK, "{joined}");
        }
        let state = left.1["encrypted"] == true;
        assert_eq!(right.1["encrypted"] == true, state, "{left:?} {right:?}");
        let late = second.enter(&carol, &guild, guild.lobby).await;
        assert_eq!(late["encrypted"] == true, state, "{late}");
        for account in [&alice, &bob, &carol] {
            let seat = second.state.voice.get(account.id).expect("a seat");
            assert_eq!(seat.encrypted, state);
        }
        second.state.db.pool.close().await;
        second.cleanup().await;
    }
    first.state.db.pool.close().await;
    first.cleanup().await;
}

pub(crate) struct Robot {
    pub(crate) id: Snowflake,
    pub(crate) token: String,
    media: GatewaySocket,
    _gateway: GatewaySocket,
}

impl Robot {
    pub(crate) async fn seated(server: &TestServer, guild: &Guild, owner: &Account) -> Self {
        let (status, created) = server
            .post(
                "/applications",
                owner,
                json!({ "name": "Robot J62b", "description": "Robot de test" }),
            )
            .await;
        assert_eq!(status, StatusCode::OK, "{created}");
        let token = created["token"].as_str().expect("bot token").to_string();
        let application = id_of(&created["application"]["id"]);
        let robot = id_of(&created["application"]["bot"]["id"]);
        let (status, installed) = server
            .post(
                &format!("/applications/{application}/install"),
                owner,
                json!({ "guild_id": guild.id.to_string(), "permissions": VIEW_CONNECT_SPEAK }),
            )
            .await;
        assert_eq!(status, StatusCode::OK, "{installed}");
        let mut gateway = connect_as(
            server,
            &Account {
                token: format!("Bot {token}"),
                id: robot,
            },
        )
        .await;
        let seat = json!({
            "op": OP_VOICE_STATE,
            "d": {
                "guild_id": guild.id.to_string(),
                "channel_id": guild.lobby.to_string(),
                "self_mute": false,
                "self_deaf": false,
            },
        });
        gateway
            .send(Message::Text(seat.to_string().into()))
            .await
            .expect("a seat");
        let update = loop {
            let frame = next_frame(&mut gateway, MEDIA_TIMEOUT)
                .await
                .expect("a voice server");
            if frame["t"] == "VOICE_SERVER_UPDATE" {
                break frame["d"].clone();
            }
        };
        assert_eq!(update["encrypted"], true, "the robot is told: {update}");
        let seat = server.state.voice.get(robot).expect("a seat");
        assert!(seat.bot && seat.encrypted);
        let address = format!("{}/api/v1/voice/bot", server.http.replacen("http", "ws", 1));
        let (mut media, _) = connect_async(&address).await.expect("bot voice upgrade");
        let hello =
            json!({ "op": "hello", "token": format!("Bot {token}"), "ticket": update["ticket"] });
        media
            .send(Message::Text(hello.to_string().into()))
            .await
            .expect("hello");
        let ready = next_frame(&mut media, MEDIA_TIMEOUT).await.expect("ready");
        assert_eq!(ready["op"], "ready", "{ready}");
        Self {
            id: robot,
            token,
            media,
            _gateway: gateway,
        }
    }

    pub(crate) async fn speak(&mut self) {
        self.media
            .send(Message::Binary(CLEAR_OPUS.to_vec().into()))
            .await
            .expect("a frame of the robot");
    }
}

#[tokio::test]
async fn a_robot_in_an_encrypted_call_is_never_heard_and_the_others_keep_encrypting() {
    let Scene {
        server,
        control,
        guild,
        accounts,
        mut peers,
        mut phones,
    } = three_in_an_encrypted_call("robot62b").await;
    let alice = accounts[0].clone();
    let mut robot = Robot::seated(&server, &guild, &alice).await;
    let everyone = expected(&accounts.iter().collect::<Vec<_>>());
    let mut all: Vec<&mut Peer> = peers.iter_mut().collect();
    settle(&server, guild.lobby, &mut all, &everyone).await;
    let mut line: Vec<&mut Phone> = phones.iter_mut().collect();
    let words = sealed_by(all[0], 0, b"entre nous");
    speak(&mut line, 0, &words).await;
    let received = line[1]
        .client
        .last_payload_from(alice.id)
        .map(<[u8]>::to_vec);
    assert_eq!(
        heard_with(&keys(all[1]), received.as_deref()).as_deref(),
        Some(b"entre nous".as_slice())
    );
    for _ in 0..10 {
        robot.speak().await;
        speak(&mut line, 0, &words).await;
    }
    for phone in &line {
        assert_eq!(phone.client.frames_from(robot.id), 0);
    }
    assert_eq!(dropped_from(control, alice.id).await, 0);
    server.cleanup().await;
}

#[tokio::test]
async fn key_packages_come_back_quickly_after_a_run_of_short_cuts() {
    let server = spawn_server("coupures").await;
    let alice = server.register("alice_coup62b").await;
    let guild = server.guild(&alice, &[]).await;
    let mut peer = Peer::new(&server, &alice, guild.lobby).await;
    server.enter(&alice, &guild, guild.lobby).await;
    for _ in 0..8 {
        peer.publish().await;
    }
    settle(&server, guild.lobby, &mut [&mut peer], &expected(&[&alice])).await;
    assert!(
        peer.rejections
            .iter()
            .all(|refused| refused["op"] != OP_KEY_PACKAGE || refused["reason"] != "rate_limited"),
        "{:?}",
        peer.rejections
    );
    server.cleanup().await;
}

#[tokio::test]
async fn a_choice_made_during_a_game_a_clip_and_a_replay_stops_none_of_them() {
    let server = spawn_server("pendant").await;
    let alice = server.register("alice_pend62b").await;
    let bob = server.register("bob_pend62b").await;
    let guild = server.guild(&alice, &[&bob]).await;
    let _sockets = (
        connect_as(&server, &alice).await,
        connect_as(&server, &bob).await,
    );
    let games = async || {
        let token = Some(bob.token.as_str());
        let (status, active) = server
            .call(Method::GET, "/activities/active", token, None)
            .await;
        assert_eq!(status, StatusCode::OK, "{active}");
        active["games"].as_array().map_or(0, Vec::len)
    };
    let agreements = json!({
        "self_stream": true,
        "allow_voice_replay": true,
        "allow_stream_clips": true,
    });
    for sealed in [false, true] {
        for account in [&alice, &bob] {
            let joined = server.enter(account, &guild, guild.lobby).await;
            assert_eq!(joined["encrypted"] == true, sealed, "{joined}");
        }
        let (status, launched) = server
            .post(
                &format!("/channels/{}/activities", guild.lobby),
                &alice,
                json!({ "activity_id": "rcord:connect4", "settings": {}, "replace": sealed }),
            )
            .await;
        assert_eq!(status, StatusCode::OK, "{launched}");
        let session = id_of(&launched["session"]["session_id"]);
        let (status, seated) = server
            .post(
                &format!("/activities/{session}/join"),
                &bob,
                json!({ "role": "player" }),
            )
            .await;
        assert_eq!(status, StatusCode::OK, "{seated}");
        let (status, agreed) = server
            .patch("/voice/state", &alice, agreements.clone())
            .await;
        assert_eq!(status, StatusCode::OK, "{agreed}");

        server.encrypt(&alice, guild.lobby, !sealed).await;
        assert_eq!(games().await, 1, "the game goes on");
        let (status, unchanged) = server
            .patch("/voice/state", &alice, json!({ "self_stream": true }))
            .await;
        assert_eq!(status, StatusCode::OK, "{unchanged}");
        for agreement in ["self_stream", "allow_voice_replay", "allow_stream_clips"] {
            assert_eq!(unchanged[agreement], true, "{unchanged}");
        }
        for account in [&alice, &bob] {
            server.leave(account).await;
        }
        let next = server.enter(&alice, &guild, guild.lobby).await;
        assert_eq!(next["encrypted"] == true, !sealed, "{next}");
        let (status, fresh) = server
            .patch("/voice/state", &alice, json!({ "self_stream": false }))
            .await;
        assert_eq!(status, StatusCode::OK, "{fresh}");
        for agreement in ["allow_voice_replay", "allow_stream_clips"] {
            assert_ne!(fresh[agreement], true, "an agreement ends with its call");
        }
        server.leave(&alice).await;
    }
    server.cleanup().await;
}
