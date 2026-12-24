use super::busy_database::slowed;
use super::confirmations::Brake;
use super::*;
use rcord_server::gateway::{presence, voice_rights};
use tokio::task::JoinHandle;

const CROWD: u64 = 40;
const CHANGES_AT_ONCE: usize = 80;
const BETWEEN_CHANGES: Duration = Duration::from_millis(100);
const READINGS_PER_SEAT: u32 = 2;
const STEPS_OF_A_READING: usize = 16;
const BETWEEN_MARKS: Duration = Duration::from_millis(2);
const MORE_LOAD: usize = 6;

struct Slowed {
    scene: Scene,
    crowd: Vec<Snowflake>,
    load: Vec<JoinHandle<()>>,
    one_pass: Duration,
}

impl Slowed {
    async fn open() -> Self {
        let scene = Scene::with_relay(false).await;
        let mut crowd = Vec::new();
        for number in 0..CROWD {
            crowd.push(scene.sits(number).await);
        }
        let load = (0..4)
            .map(|_| tokio::spawn(slowed(scene.state.db.rights.clone())))
            .collect();
        let started = Instant::now();
        voice_state::reconcile(&scene.state, scene.room.guild_id).await;
        let one_pass = started.elapsed();
        Self {
            scene,
            crowd,
            load,
            one_pass,
        }
    }

    fn changes(&mut self, guild_id: Snowflake, count: usize) {
        for _ in 0..count {
            let state = self.scene.state.clone();
            self.load.push(tokio::spawn(async move {
                voice_state::reconcile(&state, guild_id).await;
            }));
        }
    }

    async fn slower(&mut self) {
        for _ in 0..MORE_LOAD {
            let load = slowed(self.scene.state.db.rights.clone());
            self.load.push(tokio::spawn(load));
        }
        let started = Instant::now();
        voice_state::reconcile(&self.scene.state, self.scene.room.guild_id).await;
        self.one_pass = started.elapsed();
    }

    fn seated(&self, id: Snowflake) -> bool {
        self.scene.state.voice.get(id).is_some()
    }
}

impl Drop for Slowed {
    fn drop(&mut self) {
        for task in &self.load {
            task.abort();
        }
        for id in &self.crowd {
            presence::disconnect(*id, *id);
        }
    }
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn a_guild_that_keeps_changing_holds_back_neither_a_withdrawal_nor_a_return_elsewhere() {
    let mut busy = Slowed::open().await;
    let limit = busy.one_pass;
    let elsewhere = busy.scene.api.room(&busy.scene.guest, &[]).await;
    let mut others = Vec::new();
    for number in 0..2 {
        others.push(busy.scene.sits_in(elsewhere, CROWD + number).await);
    }
    busy.crowd.extend(&others);
    let (denied, suspended) = (others[0], others[1]);
    busy.changes(busy.scene.room.guild_id, CHANGES_AT_ONCE);
    tokio::time::sleep(BETWEEN_CHANGES).await;
    busy.scene
        .set_quietly(
            elsewhere,
            denied,
            Permissions::empty(),
            Permissions::CONNECT,
        )
        .await;
    busy.changes(elsewhere.guild_id, 1);
    voice_rights::suspend_person(&busy.scene.state, suspended);
    let started = Instant::now();
    assert!(within(limit, async || !busy.seated(denied)).await);
    let withdrawn = started.elapsed();
    let invited = async || busy.scene.state.voice.held().is_empty();
    assert!(within(limit, invited).await, "nobody was invited back");
    println!(
        "one pass {limit:?}, withdrawal elsewhere {withdrawn:?}, return {:?}",
        started.elapsed()
    );
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn a_return_does_not_wait_for_every_late_reading_of_another_guild() {
    let mut busy = Slowed::open().await;
    let elsewhere = busy.scene.api.room(&busy.scene.guest, &[]).await;
    let suspended = busy.scene.sits_in(elsewhere, CROWD).await;
    busy.crowd.push(suspended);
    busy.slower().await;
    let limit = busy.one_pass / 2;
    busy.scene.state.voice.doubt_guild(busy.scene.room.guild_id);
    voice_rights::suspend_person(&busy.scene.state, suspended);
    let started = Instant::now();
    let invited = async || busy.scene.state.voice.held().is_empty();
    assert!(within(limit, invited).await, "nobody was invited back");
    println!("return in {:?}, limit {limit:?}", started.elapsed());
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn a_late_reading_does_not_wait_for_the_seats_another_pass_is_reading() {
    let mut busy = Slowed::open().await;
    let elsewhere = busy.scene.api.room(&busy.scene.guest, &[]).await;
    let mut others = Vec::new();
    for number in 0..2 {
        others.push(busy.scene.sits_in(elsewhere, CROWD + number).await);
    }
    busy.crowd.extend(&others);
    let (denied, suspended) = (others[0], others[1]);
    busy.slower().await;
    let limit = busy.one_pass / 2;
    voice_state::reconcile(&busy.scene.state, elsewhere.guild_id).await;
    busy.changes(busy.scene.room.guild_id, CHANGES_AT_ONCE);
    tokio::time::sleep(BETWEEN_CHANGES).await;
    let (none, connect) = (Permissions::empty(), Permissions::CONNECT);
    busy.scene
        .set_quietly(elsewhere, denied, none, connect)
        .await;
    busy.scene.state.voice.doubt_guild(elsewhere.guild_id);
    voice_rights::suspend_person(&busy.scene.state, suspended);
    let started = Instant::now();
    assert!(within(limit, async || !busy.seated(denied)).await);
    println!("late reading in {:?}, limit {limit:?}", started.elapsed());
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn everybody_without_the_right_is_out_after_two_readings_each_while_changes_keep_falling() {
    let mut busy = Slowed::open().await;
    let room = busy.scene.room;
    let limit = busy.one_pass * (READINGS_PER_SEAT + 2);
    let state = busy.scene.state.clone();
    busy.load.push(tokio::spawn(async move {
        loop {
            state.voice.doubt_guild(room.guild_id);
            tokio::time::sleep(BETWEEN_CHANGES).await;
        }
    }));
    for id in &busy.crowd {
        busy.scene
            .set_quietly(room, *id, Permissions::empty(), Permissions::CONNECT)
            .await;
    }
    busy.changes(room.guild_id, 1);
    let started = Instant::now();
    let out = async || !busy.crowd.iter().any(|id| busy.seated(*id));
    assert!(within(limit, out).await, "still seated without the right");
    println!("everybody out in {:?}, limit {limit:?}", started.elapsed());
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn a_right_given_back_while_it_is_read_never_ends_the_seat() {
    let scene = Scene::with_relay(false).await;
    let (none, connect) = (Permissions::empty(), Permissions::CONNECT);
    let give_back = async || {
        scene
            .set_quietly(scene.room, scene.guest.id, connect, none)
            .await;
    };
    let mut overtaken = 0;
    for steps in 0..STEPS_OF_A_READING {
        give_back().await;
        scene.api.join(&scene.guest, scene.room).await;
        let seat = scene.occupation_of(&scene.guest);
        scene
            .deny_quietly(scene.room, &scene.guest, Permissions::CONNECT)
            .await;
        let mut brake = Brake::on(&scene.state).await;
        let state = scene.state.clone();
        let reading = tokio::spawn(async move {
            voice_rights::review(&state, state.voice.seats()).await;
        });
        tokio::time::sleep(BETWEEN_MARKS).await;
        for _ in 0..steps {
            brake.step().await;
        }
        if reading.is_finished() {
            break;
        }
        give_back().await;
        scene.state.voice.doubt_guild(scene.room.guild_id);
        drop(brake);
        while !reading.is_finished() {
            scene.state.voice.doubt_guild(scene.room.guild_id);
            tokio::time::sleep(BETWEEN_MARKS).await;
        }
        assert_eq!(scene.occupation_of(&scene.guest), seat, "after {steps}");
        overtaken += 1;
    }
    assert!(overtaken > 3, "{overtaken}");
}
