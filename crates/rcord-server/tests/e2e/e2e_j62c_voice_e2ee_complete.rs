use crate::e2e_j62a_voice_mls::{
    connect_as, expected, settle, spawn_server, Account, Guild, Peer, TestServer,
};
use crate::e2e_j62b_voice_frames::{
    heard_with, keys, sealed_by, seats, Robot, CLEAR_OPUS, NEEDS_ENCRYPTION,
};
use crate::e2e_voice_relay::Relay;
use rcord_mls::frames::{open, seal, Media};
use rcord_mls::Session;
use rcord_proto::ids::Snowflake;
use rcord_proto::relay::{RelayKind, RELAY_FLAG_KEYFRAME};
use rcord_proto::voice::{is_sealed_frame, VideoSource};
use reqwest::StatusCode;
use serde_json::json;

const WORDS: &[u8] = b"des mots que le serveur ne doit pas lire";

struct Room {
    server: TestServer,
    guild: Guild,
    accounts: Vec<Account>,
    peers: Vec<Peer>,
}

fn address(server: &TestServer) -> String {
    format!(
        "{}/api/v1/voice/relay",
        server.http.replacen("http", "ws", 1)
    )
}

async fn without_direct_link(server: &TestServer, account: &Account) -> Relay {
    let mut relay = Relay::at(
        &address(server),
        json!({ "op": "hello", "token": account.token, "webrtc": false }),
    )
    .await;
    relay.control("ready").await;
    relay
}

async fn three_without_a_direct_link(label: &str) -> (Room, Vec<Relay>) {
    let server = spawn_server(label).await;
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
    let mut relays = Vec::new();
    for account in &accounts {
        let mut peer = Peer::new(&server, account, guild.lobby).await;
        peer.roster.clone_from(&everyone);
        let joined = server.enter(account, &guild, guild.lobby).await;
        assert_eq!(joined["encrypted"], true, "{joined}");
        peer.publish().await;
        peers.push(peer);
        relays.push(without_direct_link(&server, account).await);
    }
    let mut seated: Vec<&mut Peer> = peers.iter_mut().collect();
    settle(&server, guild.lobby, &mut seated, &everyone).await;
    let room = Room {
        server,
        guild,
        accounts,
        peers,
    };
    (room, relays)
}

fn covered(
    peer: &Peer,
    media: Media,
    counter: u32,
    words: &[u8],
    clear: &[(usize, usize)],
) -> Vec<u8> {
    let session = peer.session.as_ref().expect("a session");
    let own = session.own_leaf().expect("a leaf");
    let sender = keys(peer)
        .into_iter()
        .find(|sender| sender.leaf == own)
        .expect("an own key");
    seal(
        &sender,
        session.epoch().expect("an epoch"),
        media,
        counter,
        words,
        clear,
    )
}

fn carries(frame: &[u8], words: &[u8]) -> bool {
    frame.windows(words.len()).any(|window| window == words)
}

async fn show(server: &TestServer, account: &Account, body: serde_json::Value) {
    let (status, told) = server.patch("/voice/state", account, body).await;
    assert_eq!(status, StatusCode::OK, "{told}");
}

#[tokio::test]
async fn the_websocket_relay_passes_sealed_frames_only_and_whoever_left_reads_none() {
    let (room, mut relays) = three_without_a_direct_link("relais62c").await;
    let Room {
        server,
        guild,
        accounts,
        mut peers,
    } = room;
    let [alice, bob, carol]: [Account; 3] = accounts.try_into().ok().expect("three accounts");
    for stamp in 0..5 {
        relays[0]
            .push(RelayKind::Audio, 0, stamp, &CLEAR_OPUS)
            .await;
        relays[0].push(RelayKind::Audio, 0, stamp, WORDS).await;
    }
    for relay in &mut relays[1..] {
        assert!(relay.silent().await, "nothing in the clear is relayed");
    }
    let said = sealed_by(&peers[0], 0, WORDS);
    assert!(is_sealed_frame(&said) && !carries(&said, WORDS));
    relays[0].push(RelayKind::Audio, 0, 7, &said).await;
    for listener in [1, 2] {
        let (kind, _, sender, stamp, payload) = relays[listener].media().await;
        assert_eq!((kind, sender, stamp), (RelayKind::Audio, alice.id, 7));
        assert_eq!(payload, said, "the relay changes nothing");
        assert_eq!(
            heard_with(&keys(&peers[listener]), Some(&payload)).as_deref(),
            Some(WORDS)
        );
    }

    let known = keys(&peers[2]);
    let mut gone = peers.pop().expect("carol");
    let mut away = relays.pop().expect("carol's relay");
    server.leave(&carol).await;
    let mut seated: Vec<&mut Peer> = peers.iter_mut().collect();
    settle(
        &server,
        guild.lobby,
        &mut seated,
        &expected(&[&alice, &bob]),
    )
    .await;
    let after = sealed_by(&peers[0], 1, WORDS);
    relays[0].push(RelayKind::Audio, 0, 8, &after).await;
    let (_, _, _, _, payload) = relays[1].media().await;
    assert_eq!(
        heard_with(&keys(&peers[1]), Some(&payload)).as_deref(),
        Some(WORDS)
    );
    assert!(away.silent().await, "whoever left receives nothing");
    assert!(away.ended().await, "and the relay closes");
    assert_eq!(heard_with(&known, Some(&after)), None);
    gone.overhear(&peers[0]);
    gone.overhear(&peers[1]);
    assert_eq!(heard_with(&keys(&gone), Some(&after)), None);
    server.cleanup().await;
}

#[tokio::test]
async fn a_camera_and_a_screen_cross_the_relay_sealed_from_the_first_full_picture() {
    let (room, mut relays) = three_without_a_direct_link("images62c").await;
    let Room {
        server,
        accounts,
        peers,
        ..
    } = room;
    let alice = accounts[0].id;
    show(
        &server,
        &accounts[0],
        json!({ "self_stream": true, "self_video": true }),
    )
    .await;
    let watch = |source: VideoSource| json!({ "user_id": alice, "source": source });
    let streams = json!([watch(VideoSource::Screen), watch(VideoSource::Camera)]);
    relays[1]
        .say(json!({ "op": "watch", "streams": streams }))
        .await;
    loop {
        let asked = relays[0].control("demand").await;
        if asked["screen"] == true && asked["camera"] == true {
            break;
        }
    }
    let picture = [&[0_u8; 10][..], WORDS].concat();
    for (counter, kind, media) in [
        (0, RelayKind::Screen, Media::Screen),
        (1, RelayKind::Camera, Media::Camera),
        (2, RelayKind::ScreenAudio, Media::ScreenAudio),
    ] {
        let stamp = u64::from(counter);
        let clear: &[(usize, usize)] = if kind.is_video() { &[(0, 10)] } else { &[] };
        relays[0]
            .push(kind, RELAY_FLAG_KEYFRAME, stamp, &picture)
            .await;
        let sealed = covered(&peers[0], media, counter, &picture, clear);
        assert!(!carries(&sealed, WORDS));
        relays[0]
            .push(kind, RELAY_FLAG_KEYFRAME, stamp, &sealed)
            .await;
        let (heard, _, sender, _, payload) = relays[1].media().await;
        assert_eq!((heard, sender), (kind, alice));
        assert_eq!(payload, sealed, "the picture in the clear is not relayed");
        let opened = keys(&peers[1])
            .iter()
            .find_map(|known| open(known, media, &payload));
        assert_eq!(opened.as_deref(), Some(picture.as_slice()));
        let taken = keys(&peers[1])
            .iter()
            .find_map(|known| open(known, Media::Voice, &payload));
        assert_eq!(taken, None, "a frame never passes for another kind");
    }
    assert!(
        relays[2].silent().await,
        "whoever does not watch receives nothing"
    );
    server.cleanup().await;
}

#[tokio::test]
async fn a_relay_opened_for_one_kind_of_call_never_serves_the_other() {
    let server = spawn_server("etat62c").await;
    let alice = server.register("alice_etat62c").await;
    let bob = server.register("bob_etat62c").await;
    let guild = server.guild(&alice, &[&bob]).await;
    let _sockets = (
        connect_as(&server, &alice).await,
        connect_as(&server, &bob).await,
    );
    for encrypted in [true, false] {
        server.encrypt(&alice, guild.lobby, !encrypted).await;
        for account in [&alice, &bob] {
            server.enter(account, &guild, guild.lobby).await;
        }
        let mut old = without_direct_link(&server, &alice).await;
        for account in [&alice, &bob] {
            server.leave(account).await;
        }
        server.encrypt(&alice, guild.lobby, encrypted).await;
        for account in [&alice, &bob] {
            let joined = server.enter(account, &guild, guild.lobby).await;
            assert_eq!(joined["encrypted"] == true, encrypted, "{joined}");
        }
        let mut listener = without_direct_link(&server, &bob).await;
        assert!(old.ended().await, "the earlier relay closes");
        assert!(listener.silent().await);
        for account in [&alice, &bob] {
            server.leave(account).await;
        }
    }
    server.cleanup().await;
}

#[tokio::test]
async fn a_robot_is_not_heard_through_the_relay_and_a_stranger_does_not_enter_it() {
    let (room, mut relays) = three_without_a_direct_link("robot62c").await;
    let Room {
        server,
        guild,
        accounts,
        mut peers,
    } = room;
    let mut robot = Robot::seated(&server, &guild, &accounts[0]).await;
    let everyone = expected(&accounts.iter().collect::<Vec<_>>());
    let mut seated: Vec<&mut Peer> = peers.iter_mut().collect();
    settle(&server, guild.lobby, &mut seated, &everyone).await;
    for _ in 0..10 {
        robot.speak().await;
    }
    for relay in &mut relays {
        assert!(relay.silent().await, "the robot is not heard");
    }
    let holders = peers[0]
        .session
        .as_ref()
        .and_then(Session::holders)
        .expect("holders");
    let listed: Vec<Snowflake> = holders
        .iter()
        .map(|holder| Snowflake::from_u64(holder.user))
        .collect();
    assert_eq!(listed.len(), 3);
    assert!(!listed.contains(&robot.id), "a robot holds no key");

    let stranger = server.register("dehors_robot62c").await;
    let mut refused = Relay::at(
        &address(&server),
        json!({ "op": "hello", "token": stranger.token }),
    )
    .await;
    assert_eq!(
        refused.control("error").await["message"],
        "not in a voice channel"
    );
    assert!(refused.ended().await);
    server.cleanup().await;
}

async fn turned_away(server: &TestServer, token: &str, reason: &str) {
    let mut refused = Relay::at(
        &address(server),
        json!({ "op": "hello", "token": token, "webrtc": false }),
    )
    .await;
    assert_eq!(refused.control("error").await["message"], reason);
    assert!(refused.silent().await, "nothing of the call is received");
    assert!(refused.ended().await);
}

#[tokio::test]
async fn neither_a_robot_seated_in_the_call_nor_a_device_that_does_not_encrypt_opens_its_relay() {
    let (room, mut relays) = three_without_a_direct_link("refus62c").await;
    let Room {
        server,
        guild,
        accounts,
        mut peers,
    } = room;
    let [alice, bob, carol]: [Account; 3] = accounts.try_into().ok().expect("three accounts");
    let robot = Robot::seated(&server, &guild, &alice).await;
    let mut seated: Vec<&mut Peer> = peers.iter_mut().collect();
    settle(
        &server,
        guild.lobby,
        &mut seated,
        &expected(&[&alice, &bob, &carol]),
    )
    .await;
    let before = server.state.relay.member_count(guild.lobby);
    for token in [robot.token.clone(), format!("Bot {}", robot.token)] {
        turned_away(&server, &token, "unauthorized").await;
    }
    let seat = server.state.voice.get(robot.id).expect("a seat");
    assert!(seat.bot && seat.channel_id == guild.lobby);
    assert_eq!(server.state.relay.member_count(guild.lobby), before);

    peers.truncate(2);
    relays.truncate(2);
    server.leave(&carol).await;
    for body in [
        json!({ "guild_id": guild.id.to_string(), "channel_id": guild.lobby.to_string() }),
        seats(&guild, guild.lobby, false),
    ] {
        let (status, refused) = server.post("/voice/join", &carol, body).await;
        assert!(status.is_client_error(), "{status} {refused}");
        assert_eq!(refused["code"], NEEDS_ENCRYPTION, "{refused}");
        turned_away(&server, &carol.token, "not in a voice channel").await;
    }

    let mut seated: Vec<&mut Peer> = peers.iter_mut().collect();
    settle(
        &server,
        guild.lobby,
        &mut seated,
        &expected(&[&alice, &bob]),
    )
    .await;
    let said = sealed_by(&peers[0], 0, WORDS);
    relays[0].push(RelayKind::Audio, 0, 9, &said).await;
    let (_, _, sender, _, payload) = relays[1].media().await;
    assert_eq!(sender, alice.id);
    assert_eq!(
        heard_with(&keys(&peers[1]), Some(&payload)).as_deref(),
        Some(WORDS),
        "the call goes on for those who encrypt"
    );
    server.cleanup().await;
}
