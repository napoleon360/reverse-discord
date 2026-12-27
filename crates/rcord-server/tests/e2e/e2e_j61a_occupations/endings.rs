use super::*;
use rcord_proto::error::VOICE_SEAT_ENDED_CODE;
use rcord_server::gateway::presence;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Absence {
    CutOff,
    NotBackSinceARestart,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Place {
    Channel,
    Direct,
    Group,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum By {
    Owner,
    Guest,
}

type Step = (By, &'static str, &'static str, &'static str);
type Ending = (&'static str, Place, &'static [Step]);

const ABSENCES: [Absence; 2] = [Absence::CutOff, Absence::NotBackSinceARestart];
const PLACES: [Place; 3] = [Place::Channel, Place::Direct, Place::Group];
const MEMBER: &str = "/guilds/{guild}/members/{guest}";
const TIMEOUT: &str = "/guilds/{guild}/members/{guest}/timeout";
const BAN: &str = "/guilds/{guild}/bans/{guest}";
const INVITE: &str = "/invites/{code}";
const SEAT: &str = "/dms/{group}/recipients/{guest}";
const FRIEND: &str = "/friends/{guest}";
const NOTHING: &str = "{}";

const REMOVED: &[Step] = &[
    (By::Owner, "DELETE", SEAT, NOTHING),
    (By::Owner, "PUT", SEAT, NOTHING),
];

const ENDINGS: [Ending; 9] = [
    (
        "timed out",
        Place::Channel,
        &[
            (By::Owner, "PATCH", TIMEOUT, r#"{"duration_secs":60}"#),
            (By::Owner, "PATCH", TIMEOUT, r#"{"duration_secs":0}"#),
        ],
    ),
    (
        "kicked",
        Place::Channel,
        &[
            (By::Owner, "DELETE", MEMBER, NOTHING),
            (By::Guest, "POST", INVITE, NOTHING),
        ],
    ),
    (
        "banned",
        Place::Channel,
        &[
            (By::Owner, "PUT", BAN, NOTHING),
            (By::Owner, "DELETE", BAN, NOTHING),
            (By::Guest, "POST", INVITE, NOTHING),
        ],
    ),
    (
        "left the server",
        Place::Channel,
        &[
            (By::Guest, "DELETE", "/guilds/{guild}/members/me", NOTHING),
            (By::Guest, "POST", INVITE, NOTHING),
        ],
    ),
    (
        "hung up in a channel",
        Place::Channel,
        &[(By::Guest, "POST", "/voice/leave", NOTHING)],
    ),
    (
        "hung up in a call",
        Place::Direct,
        &[(By::Guest, "POST", "/voice/leave", NOTHING)],
    ),
    (
        "blocked",
        Place::Direct,
        &[
            (By::Owner, "PUT", "/friends/{guest}/block", NOTHING),
            (By::Owner, "DELETE", FRIEND, NOTHING),
        ],
    ),
    ("removed from the group", Place::Group, REMOVED),
    (
        "left the group",
        Place::Group,
        &[
            (By::Guest, "DELETE", "/dms/{group}/recipients/@me", NOTHING),
            (By::Owner, "PUT", SEAT, NOTHING),
        ],
    ),
];

struct Away {
    scene: Scene,
    code: String,
    direct: Value,
    group: Value,
    carol: Account,
}

impl Away {
    async fn new() -> Self {
        let scene = Scene::with_relay(false).await;
        let carol = scene.api.authenticate("register", "carol_guest").await;
        for friend in [&scene.guest, &carol] {
            scene.befriend(friend).await;
        }
        let direct = scene.conversation(&[&scene.guest]).await;
        let group = scene.conversation(&[&scene.guest, &carol]).await;
        let invites = format!("/guilds/{}/invites", scene.room.guild_id);
        let api = &scene.api;
        let invite = api
            .done(Method::POST, &invites, &scene.owner, json!({}))
            .await;
        let code = invite["code"].as_str().expect("a code").to_owned();
        Self {
            scene,
            code,
            direct,
            group,
            carol,
        }
    }

    fn target(&self, place: Place) -> Value {
        match place {
            Place::Channel => self.scene.room.target(),
            Place::Direct => self.direct.clone(),
            Place::Group => self.group.clone(),
        }
    }

    async fn cut_from(&self, account: &Account, place: Place) {
        let gateway = self.scene.api.gateway(account).await;
        self.scene.call(account, &self.target(place)).await;
        self.scene.is_cut_off(gateway, account).await;
    }

    async fn becomes_absent(&mut self, absence: Absence, place: Place) {
        match absence {
            Absence::CutOff => self.cut_from(&self.scene.guest, place).await,
            Absence::NotBackSinceARestart => {
                let guest = &self.scene.guest;
                let gateway = self.scene.api.gateway(guest).await;
                self.scene.call(guest, &self.target(place)).await;
                self.restarts(vec![gateway]).await;
            }
        }
    }

    async fn restarts(&mut self, gateways: Vec<Gateway>) {
        self.scene.restarts().await;
        drop(gateways);
        let people = [&self.scene.owner, &self.scene.guest, &self.carol];
        let nobody = async || {
            people
                .iter()
                .all(|account| !presence::is_connected(account.id))
        };
        assert!(within(PATIENCE, nobody).await);
    }

    async fn talks(&self, place: Place) -> Vec<Gateway> {
        let mut gateways = Vec::new();
        for account in [&self.scene.owner, &self.scene.guest] {
            gateways.push(self.scene.api.gateway(account).await);
            self.scene.call(account, &self.target(place)).await;
        }
        gateways
    }

    async fn talks_then_restarts(&mut self, place: Place) {
        let gateways = self.talks(place).await;
        self.restarts(gateways).await;
    }

    async fn plays(&self, steps: &[Step]) {
        let group = self.group["dm_id"].snowflake().expect("a group");
        for (by, method, path, body) in steps {
            let path = path
                .replace("{guild}", &self.scene.room.guild_id.to_string())
                .replace("{guest}", &self.scene.guest.id.to_string())
                .replace("{group}", &group.to_string())
                .replace("{code}", &self.code);
            let account = match by {
                By::Owner => &self.scene.owner,
                By::Guest => &self.scene.guest,
            };
            let method = method.parse().expect("a method");
            let body = serde_json::from_str(body).expect("a body");
            self.scene.api.done(method, &path, account, body).await;
        }
    }

    async fn returns(&self, account: &Account, place: Place) -> (StatusCode, Value, Option<Value>) {
        let mut back = self.target(place);
        back["returning"] = json!(true);
        let api = &self.scene.api;
        let (status, answer) = api.call(Method::POST, "/voice/join", account, back).await;
        let seat = self.scene.state.voice.get(account.id);
        let seat = seat.map(|seat| match seat.guild_id {
            Some(guild_id) => json!({ "guild_id": guild_id, "channel_id": seat.channel_id }),
            None => json!({ "dm_id": seat.channel_id }),
        });
        (status, answer["code"].clone(), seat)
    }

    async fn disconnects(&self, by: &Account) -> StatusCode {
        let (guild, guest) = (self.scene.room.guild_id, self.scene.guest.id);
        let path = format!("/guilds/{guild}/voice-states/{guest}");
        let body = json!({ "disconnect": true });
        self.scene.api.call(Method::PATCH, &path, by, body).await.0
    }

    async fn comes_back(&self, account: &Account, place: Place, why: &str) {
        let expected = (StatusCode::OK, Value::Null, Some(self.target(place)));
        assert_eq!(self.returns(account, place).await, expected, "{why}");
    }

    async fn stays_out(&self, account: &Account, place: Place, why: &str) {
        let expected = (StatusCode::CONFLICT, json!(VOICE_SEAT_ENDED_CODE), None);
        assert_eq!(self.returns(account, place).await, expected, "{why}");
    }
}

#[tokio::test]
async fn an_absence_alone_never_keeps_a_device_out() {
    for absence in ABSENCES {
        for place in PLACES {
            let mut away = Away::new().await;
            away.becomes_absent(absence, place).await;
            let why = format!("{absence:?}, {place:?}");
            away.comes_back(&away.scene.guest, place, &why).await;
        }
    }
}

#[tokio::test]
async fn an_end_decided_for_somebody_absent_keeps_the_device_out_until_the_person_asks() {
    let mut wrong = Vec::new();
    for absence in ABSENCES {
        for (ending, place, steps) in ENDINGS {
            let mut away = Away::new().await;
            away.becomes_absent(absence, place).await;
            let guest = &away.scene.guest;
            away.plays(steps).await;
            let (status, code, seat) = away.returns(guest, place).await;
            if (status, &code, &seat)
                != (StatusCode::CONFLICT, &json!(VOICE_SEAT_ENDED_CODE), &None)
            {
                wrong.push(format!("{ending}, {absence:?}: {status} {code} {seat:?}"));
                continue;
            }
            let entered = away.scene.enters(guest, &away.target(place)).await;
            assert_eq!(entered, StatusCode::OK, "{ending}, {absence:?}: asked");
        }
    }
    assert!(wrong.is_empty(), "came back alone: {wrong:#?}");
}

#[tokio::test]
async fn a_member_disconnected_while_absent_does_not_come_back_without_asking() {
    for absence in ABSENCES {
        let why = format!("{absence:?}");
        let mut away = Away::new().await;
        away.becomes_absent(absence, Place::Channel).await;
        let guest = &away.scene.guest;
        assert_eq!(
            away.disconnects(guest).await,
            StatusCode::FORBIDDEN,
            "{why}"
        );
        away.comes_back(guest, Place::Channel, &why).await;
        let mut away = Away::new().await;
        away.becomes_absent(absence, Place::Channel).await;
        let (owner, guest) = (&away.scene.owner, &away.scene.guest);
        assert_eq!(away.disconnects(owner).await, StatusCode::OK, "{why}");
        away.stays_out(guest, Place::Channel, &why).await;
        assert_eq!(
            away.disconnects(owner).await,
            StatusCode::BAD_REQUEST,
            "{why}"
        );
    }
}

#[tokio::test]
async fn a_call_declined_elsewhere_brings_no_device_back_and_goes_on_for_the_others() {
    for absence in ABSENCES {
        for declines in [false, true] {
            let mut away = Away::new().await;
            let why = format!("{absence:?}, declined: {declines}");
            away.becomes_absent(absence, Place::Group).await;
            let (api, group) = (&away.scene.api, away.target(Place::Group));
            let there = [&away.scene.owner, &away.carol];
            for account in there {
                away.scene.call(account, &group).await;
            }
            let seated = there.map(|account| away.scene.occupation_of(account));
            let call = format!("/dms/{}/call", group["dm_id"].snowflake().expect("a group"));
            let ring = format!("{call}/ring");
            api.done(Method::POST, &ring, there[0], json!({})).await;
            let guest = &away.scene.guest;
            if declines {
                let decline = format!("{call}/decline");
                api.done(Method::POST, &decline, guest, json!({})).await;
                away.stays_out(guest, Place::Group, &why).await;
                assert_eq!(away.scene.enters(guest, &group).await, StatusCode::OK);
            } else {
                away.comes_back(guest, Place::Group, &why).await;
            }
            assert_eq!(
                there.map(|account| away.scene.occupation_of(account)),
                seated
            );
        }
    }
}

#[tokio::test]
async fn leaving_a_group_never_touches_a_place_held_elsewhere() {
    let away = Away::new().await;
    let guest = &away.scene.guest;
    away.scene.api.join(guest, away.scene.room).await;
    let seated = away.scene.occupation_of(guest);
    away.plays(REMOVED).await;
    assert_eq!(away.scene.occupation_of(guest), seated);
    let mut away = Away::new().await;
    away.becomes_absent(Absence::CutOff, Place::Channel).await;
    away.plays(REMOVED).await;
    away.comes_back(&away.scene.guest, Place::Channel, "cut off from a channel")
        .await;
}

#[tokio::test]
async fn a_call_taken_up_after_a_restart_is_over_for_everybody_once_the_last_one_hangs_up() {
    for place in [Place::Direct, Place::Group] {
        let mut away = Away::new().await;
        away.talks_then_restarts(place).await;
        let (owner, guest) = (&away.scene.owner, &away.scene.guest);
        away.comes_back(owner, place, "the first one").await;
        away.scene.leave(owner).await;
        away.stays_out(guest, place, "hung up").await;
        let mut away = Away::new().await;
        away.talks_then_restarts(place).await;
        let (owner, guest) = (&away.scene.owner, &away.scene.guest);
        let gateway = away.scene.api.gateway(owner).await;
        away.comes_back(owner, place, "the first one").await;
        away.scene.is_cut_off(gateway, owner).await;
        away.comes_back(guest, place, "the first one was cut off again")
            .await;
        away.comes_back(owner, place, "back in turn").await;
    }
}

#[tokio::test]
async fn a_call_left_before_anybody_is_back_in_it_brings_no_other_device_back() {
    const LEFT: [(&str, Step); 3] = [
        ("hung up", (By::Owner, "POST", "/voice/leave", NOTHING)),
        (
            "declined",
            (By::Owner, "POST", "/dms/{call}/call/decline", NOTHING),
        ),
        (
            "blocked",
            (By::Owner, "PUT", "/friends/{guest}/block", NOTHING),
        ),
    ];
    for restarted in [false, true] {
        for (ending, (_, method, path, body)) in LEFT {
            let mut away = Away::new().await;
            if restarted {
                away.talks_then_restarts(Place::Direct).await;
            } else {
                for account in [&away.scene.owner, &away.scene.guest] {
                    away.cut_from(account, Place::Direct).await;
                }
            }
            let why = format!("{ending}, restarted: {restarted}");
            let call = away.direct["dm_id"].snowflake().expect("a conversation");
            let path = path.replace("{call}", &call.to_string());
            away.plays(&[(By::Owner, method, path.leak(), body)]).await;
            if ending == "blocked" {
                away.plays(&[(By::Owner, "DELETE", FRIEND, NOTHING)]).await;
                away.scene.befriend(&away.scene.guest).await;
            }
            away.stays_out(&away.scene.guest, Place::Direct, &why).await;
            away.stays_out(&away.scene.owner, Place::Direct, &why).await;
        }
        let mut away = Away::new().await;
        if restarted {
            away.talks_then_restarts(Place::Direct).await;
        } else {
            for account in [&away.scene.owner, &away.scene.guest] {
                away.cut_from(account, Place::Direct).await;
            }
        }
        let (owner, guest) = (&away.scene.owner, &away.scene.guest);
        away.scene.call(owner, &away.direct).await;
        away.comes_back(
            guest,
            Place::Direct,
            "the other one clicked into the same call",
        )
        .await;
    }
}
