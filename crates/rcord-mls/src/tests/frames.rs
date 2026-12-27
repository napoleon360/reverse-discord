use std::collections::BTreeSet;

use serde::Deserialize;

use super::{overhear_with, Net};
use crate::frames::{open, read, seal, Media};
use crate::{SenderKey, Session, SENDER_KEY_BYTES};

const VECTORS: &str = include_str!("../../../../docs/protocol/voice-frames-vectors.json");

#[derive(Deserialize)]
struct Vectors {
    version: u8,
    key: String,
    frames: Vec<Vector>,
    refused: Vec<Refused>,
}

#[derive(Deserialize)]
struct Vector {
    name: String,
    media: String,
    epoch: u64,
    leaf: u32,
    counter: u32,
    plain: String,
    clear: Vec<(usize, usize)>,
    sealed: String,
}

#[derive(Deserialize)]
struct Refused {
    name: String,
    frame: String,
}

fn bytes(hex: &str) -> Vec<u8> {
    (0..hex.len())
        .step_by(2)
        .map(|at| u8::from_str_radix(&hex[at..at + 2], 16).expect("hexadecimal"))
        .collect()
}

fn media(name: &str) -> Media {
    match name {
        "voice" => Media::Voice,
        "screen-audio" => Media::ScreenAudio,
        "camera" => Media::Camera,
        "screen" => Media::Screen,
        other => panic!("{other}"),
    }
}

fn keys(session: &Session) -> Vec<SenderKey> {
    session.sender_keys().unwrap_or_default()
}

fn own_key(session: &Session) -> SenderKey {
    let own = session.own_leaf().expect("a leaf");
    keys(session)
        .into_iter()
        .find(|sender| sender.leaf == own)
        .expect("the key of one's own leaf")
}

#[test]
fn the_shared_vectors_seal_and_open_the_same_way_as_in_the_browser() {
    let vectors: Vectors = serde_json::from_str(VECTORS).expect("vectors");
    assert_eq!(vectors.version, crate::frames::VERSION);
    assert_eq!(vectors.frames.len(), 8);
    for vector in &vectors.frames {
        let name = &vector.name;
        let sender = SenderKey {
            leaf: vector.leaf,
            user: 1,
            key: bytes(&vectors.key),
        };
        let kind = media(&vector.media);
        let (plain, sealed) = (bytes(&vector.plain), bytes(&vector.sealed));
        assert_eq!(
            seal(
                &sender,
                vector.epoch,
                kind,
                vector.counter,
                &plain,
                &vector.clear
            ),
            sealed,
            "{name}"
        );
        assert!(rcord_proto::voice::is_sealed_frame(&sealed), "{name}");
        let (trailer, length) = read(&sealed).expect("a trailer");
        assert_eq!(length, plain.len(), "{name}");
        assert_eq!(trailer.counter, vector.counter, "{name}");
        assert_eq!(trailer.epoch, vector.epoch % 16_384, "{name}");
        assert_eq!(trailer.leaf, vector.leaf, "{name}");
        assert_eq!(trailer.clear, vector.clear, "{name}");
        assert_eq!(open(&sender, kind, &sealed), Some(plain), "{name}");
        let other = if kind == Media::Voice {
            Media::ScreenAudio
        } else {
            Media::Voice
        };
        assert_eq!(open(&sender, other, &sealed), None, "{name}");
        for at in 0..sealed.len() {
            let mut altered = sealed.clone();
            altered[at] ^= 0x01;
            assert_eq!(open(&sender, kind, &altered), None, "{name}, byte {at}");
        }
    }
    for refused in &vectors.refused {
        assert!(
            read(&bytes(&refused.frame)).is_none(),
            "{} is not a sealed frame",
            refused.name
        );
    }
}

#[test]
fn every_member_derives_the_same_key_for_each_leaf_and_no_key_serves_twice() {
    let mut net = Net::new();
    let mut seen: BTreeSet<Vec<u8>> = BTreeSet::new();
    let mut expected = 0;
    for user in 1..=5 {
        net.enter(user);
        net.settle();
        let members: Vec<u64> = (1..=user).collect();
        net.assert_converged(&members);
        let shared = keys(&net.clients[&1]);
        for member in &members {
            let session = &net.clients[member];
            assert_eq!(keys(session), shared, "keys seen by {member}");
            assert_eq!(own_key(session).user, *member);
        }
        let users: BTreeSet<u64> = shared.iter().map(|sender| sender.user).collect();
        let leaves: BTreeSet<u32> = shared.iter().map(|sender| sender.leaf).collect();
        assert_eq!(users, members.iter().copied().collect());
        assert_eq!(leaves.len(), members.len());
        assert!(shared
            .iter()
            .all(|sender| sender.key.len() == SENDER_KEY_BYTES && sender.leaf < 128));
        expected += shared.len();
        seen.extend(shared.into_iter().map(|sender| sender.key));
    }
    assert_eq!(seen.len(), expected, "one key per leaf and per epoch");
}

#[test]
fn every_member_lists_the_same_holders_and_a_return_shows_another_key() {
    let mut net = Net::new();
    for user in 1..=3 {
        net.enter(user);
        net.settle();
    }
    let listed = net.clients[&1].holders().expect("holders");
    assert_eq!(listed.len(), 3);
    for (user, session) in &net.clients {
        assert_eq!(session.holders().as_ref(), Some(&listed), "seen by {user}");
        let own = listed
            .iter()
            .find(|holder| holder.user == *user)
            .expect("one's own line");
        assert_eq!(own.signature_key, session.signature_key());
        assert_eq!(Some(own.leaf), session.own_leaf());
    }
    net.republish(2);
    net.settle();
    net.assert_converged(&[1, 2, 3]);
    let after = net.clients[&1].holders().expect("holders");
    for before in &listed {
        let now = after
            .iter()
            .find(|holder| holder.user == before.user)
            .expect("the same people");
        assert_eq!(
            now.signature_key == before.signature_key,
            before.user != 2,
            "only the returned member shows another key"
        );
    }
}

#[test]
fn two_engines_of_the_same_account_never_share_a_sender_key() {
    let mut net = Net::new();
    for user in 1..=2 {
        net.enter(user);
        net.settle();
    }
    let before = own_key(&net.clients[&2]);
    net.republish(2);
    net.settle();
    net.assert_converged(&[1, 2]);
    let after = own_key(&net.clients[&2]);
    assert_ne!(before.key, after.key);
    let epoch = net.clients[&1].epoch().expect("an epoch");
    let frame = seal(&after, epoch, Media::Voice, 0, b"after the return", &[]);
    assert_eq!(open(&before, Media::Voice, &frame), None);
    let heard = keys(&net.clients[&1])
        .into_iter()
        .find(|sender| sender.user == 2)
        .expect("the returned member");
    assert_eq!(
        open(&heard, Media::Voice, &frame).as_deref(),
        Some(b"after the return".as_slice())
    );
}

#[test]
fn whoever_left_reads_no_frame_of_the_next_epochs_even_with_every_relayed_message() {
    let mut net = Net::new();
    for user in 1..=3 {
        net.enter(user);
        net.settle();
    }
    let speak = |net: &Net| {
        let session = &net.clients[&1];
        let epoch = session.epoch().expect("an epoch");
        let words = format!("words of epoch {epoch}").into_bytes();
        let frame = seal(&own_key(session), epoch, Media::Voice, 7, &words, &[]);
        (words, frame)
    };
    let hears = |known: &[SenderKey], frame: &[u8]| {
        known
            .iter()
            .filter_map(|sender| open(sender, Media::Voice, frame))
            .next()
    };
    let (words, before) = speak(&net);
    let mut gone = net.leave(3).expect("the session of whoever left");
    assert_eq!(hears(&keys(&gone), &before), Some(words));
    net.settle();
    let mut spoken = vec![speak(&net)];
    net.enter(4);
    net.settle();
    spoken.push(speak(&net));
    net.republish(2);
    net.settle();
    spoken.push(speak(&net));
    let mut known = keys(&gone);
    overhear_with(&mut gone, &net.relayed, |session| {
        known.extend(keys(session));
    });
    for (words, frame) in &spoken {
        assert_eq!(hears(&known, frame), None);
        let member = if *frame == spoken[2].1 {
            hears(&keys(&net.clients[&4]), frame)
        } else {
            Some(words.clone())
        };
        assert_eq!(member.as_ref(), Some(words));
    }
}

#[test]
fn a_member_who_withdraws_leaves_the_group_and_reads_nothing_until_a_new_key_package() {
    let mut net = Net::new();
    for user in 1..=3 {
        net.enter(user);
        net.settle();
    }
    let known = keys(&net.clients[&3]);
    let out = net.room.withdraw(&net.ds, 3, net.now);
    let session = net.clients.remove(&3).expect("the engine that stopped");
    drop(session);
    net.emit(out);
    net.settle();
    net.assert_converged(&[1, 2]);
    let epoch = net.clients[&1].epoch().expect("an epoch");
    let frame = seal(
        &own_key(&net.clients[&1]),
        epoch,
        Media::Camera,
        1,
        b"\x11picture",
        &[(0, 1)],
    );
    assert!(known
        .iter()
        .all(|sender| open(sender, Media::Camera, &frame).is_none()));
    net.republish(3);
    net.settle();
    net.assert_converged(&[1, 2, 3]);
}

#[test]
fn a_designated_member_who_withdraws_gives_its_turn_up_for_the_next_batches_too() {
    let mut net = Net::new();
    for user in 1..=5 {
        net.enter(user);
        net.settle();
    }
    net.hold(1);
    net.hold(2);
    net.leave(5);
    net.settle();
    for designated in [1, 2] {
        assert_eq!(net.room.committer(), Some(designated));
        let out = net.room.withdraw(&net.ds, designated, net.now);
        net.emit(out);
        net.settle();
    }
    net.release(1);
    net.release(2);
    for user in [1, 2] {
        net.republish(user);
        net.settle();
    }
    net.assert_converged(&[1, 2, 3, 4]);
    net.hold(1);
    net.hold(2);
    net.enter(6);
    net.settle();
    assert_eq!(net.room.committer(), None, "somebody else answered at once");
    assert_eq!(net.committers.last(), Some(&3));
    net.leave(6);
    net.settle();
    assert_eq!(net.room.committer(), None);
    assert_eq!(net.committers.last(), Some(&3));
}

#[test]
fn a_founder_who_withdraws_founds_again_only_when_nobody_else_can() {
    let mut net = Net::new();
    for user in 1..=3 {
        net.hold(user);
        net.enter(user);
        net.settle();
    }
    assert_eq!(net.room.founder(), Some(1));
    let out = net.room.withdraw(&net.ds, 1, net.now);
    net.emit(out);
    net.settle();
    assert_eq!(net.room.founder(), Some(2));
    net.republish(1);
    net.settle();
    let out = net.room.withdraw(&net.ds, 2, net.now);
    net.emit(out);
    net.settle();
    assert_eq!(net.room.founder(), Some(3));
}
