use super::busy_database::slowed;
use super::*;
use rcord_db::repos::voice_rights::{Pace, STATEMENTS};
use rcord_server::gateway::{presence, voice_rights};
use tokio::sync::Semaphore;
use tokio::task::JoinHandle;

const CROWD: u64 = 40;
const CHANGES_AT_ONCE: usize = 80;
const BETWEEN_CHANGES: Duration = Duration::from_millis(100);
const ROUNDS_TO_WITHDRAW: u32 = 3;
const BETWEEN_ROUNDS: Duration = Duration::from_millis(50);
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
        change_followed(&scene.state, scene.room.guild_id).await;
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
                change_followed(&state, guild_id).await;
            }));
        }
    }

    async fn slower(&mut self) {
        for _ in 0..MORE_LOAD {
            let load = slowed(self.scene.state.db.rights.clone());
            self.load.push(tokio::spawn(load));
        }
        let started = Instant::now();
        change_followed(&self.scene.state, self.scene.room.guild_id).await;
        self.one_pass = started.elapsed();
    }

    fn bound(&self) -> Duration {
        self.one_pass * ROUNDS_TO_WITHDRAW + BETWEEN_ROUNDS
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
    let limit = busy.bound();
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
        "one pass {:?}, limit {limit:?}, withdrawal elsewhere {withdrawn:?}, return {:?}",
        busy.one_pass,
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
    let limit = busy.bound();
    voice_round::mark(&busy.scene.state, Mark::Guild(busy.scene.room.guild_id));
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
    let limit = busy.bound();
    change_followed(&busy.scene.state, elsewhere.guild_id).await;
    busy.changes(busy.scene.room.guild_id, CHANGES_AT_ONCE);
    tokio::time::sleep(BETWEEN_CHANGES).await;
    let (none, connect) = (Permissions::empty(), Permissions::CONNECT);
    busy.scene
        .set_quietly(elsewhere, denied, none, connect)
        .await;
    voice_round::mark(&busy.scene.state, Mark::Guild(elsewhere.guild_id));
    voice_rights::suspend_person(&busy.scene.state, suspended);
    let started = Instant::now();
    assert!(within(limit, async || !busy.seated(denied)).await);
    println!("late reading in {:?}, limit {limit:?}", started.elapsed());
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn everybody_without_the_right_is_out_after_two_readings_each_while_changes_keep_falling() {
    let mut busy = Slowed::open().await;
    let room = busy.scene.room;
    let limit = busy.bound();
    let state = busy.scene.state.clone();
    busy.load.push(tokio::spawn(async move {
        loop {
            voice_round::mark(&state, Mark::Guild(room.guild_id));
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
    println!(
        "everybody out in {:?}, one pass {:?}, limit {limit:?}",
        started.elapsed(),
        busy.one_pass
    );
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn a_right_given_back_while_it_is_read_never_ends_the_seat() {
    const NEVER: usize = usize::MAX >> 4;
    let scene = Scene::with_relay(false).await;
    let (none, connect) = (Permissions::empty(), Permissions::CONNECT);
    let give_back = async || {
        scene
            .set_quietly(scene.room, scene.guest.id, connect, none)
            .await;
    };
    let mut overtaken = 0;
    for steps in 0..STATEMENTS {
        give_back().await;
        scene.api.join(&scene.guest, scene.room).await;
        let seat = scene.occupation_of(&scene.guest);
        scene
            .deny_quietly(scene.room, &scene.guest, Permissions::CONNECT)
            .await;
        let gate = Arc::new(Semaphore::new(steps));
        let (turns, reached) = (gate.clone(), Arc::new(Notify::new()));
        let seen = reached.clone();
        let pace: Pace = Arc::new(move |statement| {
            let turns = turns.clone();
            if statement == steps {
                seen.notify_one();
            }
            Box::pin(async move {
                let turn = turns.acquire().await;
                turn.map(tokio::sync::SemaphorePermit::forget)
                    .map_err(|_| sqlx::Error::PoolClosed)
            })
        });
        let rounds = &scene.state.rights.rounds;
        rounds.keep_pace(Some(pace));
        let state = scene.state.clone();
        let reading = tokio::spawn(async move {
            read_again(&state).await;
        });
        reached.notified().await;
        assert!(!reading.is_finished(), "read before the end");
        give_back().await;
        voice_round::mark(&scene.state, Mark::Guild(scene.room.guild_id));
        rounds.keep_pace(None);
        gate.add_permits(NEVER);
        while !reading.is_finished() {
            voice_round::mark(&scene.state, Mark::Guild(scene.room.guild_id));
            tokio::time::sleep(BETWEEN_MARKS).await;
        }
        assert_eq!(scene.occupation_of(&scene.guest), seat, "after {steps}");
        overtaken += 1;
    }
    assert_eq!(overtaken, STATEMENTS);
}
