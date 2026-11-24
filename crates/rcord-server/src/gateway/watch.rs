use crate::gateway::dispatcher::GatewayEvent;
use crate::state::AppState;
use rcord_common::time::unix_now_ms;
use rcord_proto::ids::{ChannelId, GuildId, UserId};
use rcord_proto::watch::{
    clean_title, watch_video_id, WatchCommand, WatchState, WatchStateEvent, WatchVideo,
    WATCH_ENDED_SLACK_SECS, WATCH_QUEUE_MAX, WATCH_QUEUE_PER_USER, WATCH_STATE_UPDATE,
};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum WatchRefusal {
    NotInVoice,
    NoSession,
    NotController,
    NotHost,
    InvalidVideo,
    QueueFull,
    InvalidPosition,
    UnknownEntry,
    UnknownHost,
}

impl WatchRefusal {
    pub fn message(self) -> &'static str {
        match self {
            Self::NotInVoice => rcord_proto::watch::WATCH_IN_VOICE,
            Self::NoSession => rcord_proto::watch::WATCH_NO_SESSION,
            Self::NotController => rcord_proto::watch::WATCH_NOT_CONTROLLER,
            Self::NotHost => rcord_proto::watch::WATCH_NOT_HOST,
            Self::InvalidVideo => "url must be a YouTube video link or identifier",
            Self::QueueFull => "the Watch Together queue is full",
            Self::InvalidPosition => "positions must be finite seconds within 48 hours",
            Self::UnknownEntry => "entry_id does not name a video of this session",
            Self::UnknownHost => "the new host must be in the voice channel",
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Change {
    Updated,
    Unchanged,
    Stopped,
}

#[derive(Clone, Debug, PartialEq)]
pub struct WatchSession {
    pub state: WatchState,
    next_entry: u64,
}

impl WatchSession {
    pub fn new(
        channel_id: ChannelId,
        guild_id: Option<GuildId>,
        host_id: UserId,
        shared_control: bool,
        now_ms: u64,
    ) -> Self {
        Self {
            state: WatchState {
                channel_id,
                guild_id,
                dm_id: guild_id.is_none().then_some(channel_id),
                host_id,
                shared_control,
                current: None,
                queue: Vec::new(),
                playing: false,
                position_secs: 0.0,
                duration_secs: None,
                updated_at_ms: now_ms,
                revision: 1,
            },
            next_entry: 1,
        }
    }

    fn touch(&mut self, now_ms: u64) -> Change {
        self.state.updated_at_ms = now_ms;
        self.state.revision += 1;
        Change::Updated
    }

    fn current_entry(&self) -> Option<u64> {
        self.state.current.as_ref().map(|video| video.entry_id)
    }

    fn require_current(&self, entry_id: u64) -> Result<(), WatchRefusal> {
        if self.current_entry() == Some(entry_id) {
            Ok(())
        } else {
            Err(WatchRefusal::UnknownEntry)
        }
    }

    fn require_controller(&self, user_id: UserId) -> Result<(), WatchRefusal> {
        if self.state.controls(user_id) {
            Ok(())
        } else {
            Err(WatchRefusal::NotController)
        }
    }

    fn require_host(&self, user_id: UserId) -> Result<(), WatchRefusal> {
        if self.state.host_id == user_id {
            Ok(())
        } else {
            Err(WatchRefusal::NotHost)
        }
    }

    fn start_video(&mut self, video: Option<WatchVideo>, now_ms: u64) -> Change {
        self.state.playing = video.is_some();
        self.state.current = video;
        self.state.position_secs = 0.0;
        self.state.duration_secs = None;
        self.touch(now_ms)
    }

    fn advance(&mut self, now_ms: u64) -> Change {
        let next = (!self.state.queue.is_empty()).then(|| self.state.queue.remove(0));
        self.start_video(next, now_ms)
    }

    pub fn enqueue(
        &mut self,
        user_id: UserId,
        url: &str,
        now_ms: u64,
    ) -> Result<Change, WatchRefusal> {
        let video_id = watch_video_id(url).ok_or(WatchRefusal::InvalidVideo)?;
        let mine = self
            .state
            .queue
            .iter()
            .filter(|video| video.added_by == user_id)
            .count();
        if self.state.queue.len() >= WATCH_QUEUE_MAX || mine >= WATCH_QUEUE_PER_USER {
            return Err(WatchRefusal::QueueFull);
        }
        let video = WatchVideo {
            entry_id: self.next_entry,
            video_id,
            title: None,
            added_by: user_id,
        };
        self.next_entry += 1;
        if self.state.current.is_none() {
            return Ok(self.start_video(Some(video), now_ms));
        }
        self.state.queue.push(video);
        Ok(self.touch(now_ms))
    }

    pub fn reassign(&mut self, host_id: UserId, now_ms: u64) -> Change {
        if self.state.host_id == host_id {
            return Change::Unchanged;
        }
        self.state.position_secs = self.state.position_at(now_ms);
        self.state.host_id = host_id;
        self.touch(now_ms)
    }

    pub fn apply(
        &mut self,
        user_id: UserId,
        command: &WatchCommand,
        now_ms: u64,
        present: &[UserId],
    ) -> Result<Change, WatchRefusal> {
        if !command.has_valid_positions() {
            return Err(WatchRefusal::InvalidPosition);
        }
        match command {
            WatchCommand::Start { url, .. } => match url {
                Some(url) => self.enqueue(user_id, url, now_ms),
                None => Ok(Change::Unchanged),
            },
            WatchCommand::Enqueue { url } => self.enqueue(user_id, url, now_ms),
            WatchCommand::Remove { entry_id } => {
                if self.current_entry() == Some(*entry_id) {
                    self.require_controller(user_id)?;
                    return Ok(self.advance(now_ms));
                }
                let index = self
                    .state
                    .queue
                    .iter()
                    .position(|video| video.entry_id == *entry_id)
                    .ok_or(WatchRefusal::UnknownEntry)?;
                if self.state.queue[index].added_by != user_id {
                    self.require_controller(user_id)?;
                }
                self.state.queue.remove(index);
                Ok(self.touch(now_ms))
            }
            WatchCommand::Play {
                entry_id,
                position_secs,
                duration_secs,
            } => {
                self.require_controller(user_id)?;
                self.require_current(*entry_id)?;
                self.state.playing = true;
                self.state.position_secs = *position_secs;
                if duration_secs.is_some() {
                    self.state.duration_secs = *duration_secs;
                }
                Ok(self.touch(now_ms))
            }
            WatchCommand::Pause {
                entry_id,
                position_secs,
            } => {
                self.require_controller(user_id)?;
                self.require_current(*entry_id)?;
                self.state.playing = false;
                self.state.position_secs = *position_secs;
                Ok(self.touch(now_ms))
            }
            WatchCommand::Seek {
                entry_id,
                position_secs,
            } => {
                self.require_controller(user_id)?;
                self.require_current(*entry_id)?;
                self.state.position_secs = *position_secs;
                Ok(self.touch(now_ms))
            }
            WatchCommand::Skip { entry_id } => {
                self.require_controller(user_id)?;
                if self.current_entry() == Some(*entry_id) {
                    Ok(self.advance(now_ms))
                } else {
                    Ok(Change::Unchanged)
                }
            }
            WatchCommand::Ended { entry_id } => {
                if self.current_entry() != Some(*entry_id) {
                    return Ok(Change::Unchanged);
                }
                let finished = self.state.duration_secs.is_some_and(|duration| {
                    self.state.position_at(now_ms) >= duration - WATCH_ENDED_SLACK_SECS
                });
                if self.state.controls(user_id) || finished {
                    Ok(self.advance(now_ms))
                } else {
                    Ok(Change::Unchanged)
                }
            }
            WatchCommand::Title { entry_id, title } => {
                self.require_controller(user_id)?;
                let cleaned = clean_title(title);
                let video = self
                    .state
                    .current
                    .iter_mut()
                    .chain(self.state.queue.iter_mut())
                    .find(|video| video.entry_id == *entry_id)
                    .ok_or(WatchRefusal::UnknownEntry)?;
                if video.title == cleaned {
                    return Ok(Change::Unchanged);
                }
                video.title = cleaned;
                Ok(self.touch(now_ms))
            }
            WatchCommand::SetShared { shared_control } => {
                self.require_host(user_id)?;
                if self.state.shared_control == *shared_control {
                    return Ok(Change::Unchanged);
                }
                self.state.position_secs = self.state.position_at(now_ms);
                self.state.shared_control = *shared_control;
                Ok(self.touch(now_ms))
            }
            WatchCommand::Transfer { host_id } => {
                self.require_host(user_id)?;
                if !present.contains(host_id) {
                    return Err(WatchRefusal::UnknownHost);
                }
                Ok(self.reassign(*host_id, now_ms))
            }
            WatchCommand::Stop => {
                self.require_host(user_id)?;
                Ok(Change::Stopped)
            }
        }
    }
}

pub fn event(
    channel_id: ChannelId,
    guild_id: Option<GuildId>,
    state: Option<WatchState>,
) -> WatchStateEvent {
    WatchStateEvent {
        channel_id,
        guild_id,
        dm_id: guild_id.is_none().then_some(channel_id),
        state,
        server_time_ms: unix_now_ms(),
    }
}

pub fn broadcast(state: &AppState, recipients: &[UserId], payload: &WatchStateEvent) {
    let value = GatewayEvent::payload(payload);
    for delivery in GatewayEvent::users(recipients, WATCH_STATE_UPDATE, &value) {
        let _ = state.events.send(delivery);
    }
}

pub fn settle(state: &AppState) {
    for (channel_id, guild_id) in state.voice.take_watch_changes() {
        let members = state.voice.members_of(channel_id);
        if members.is_empty() {
            continue;
        }
        let snapshot = state.voice.watch_of(channel_id);
        broadcast(state, &members, &event(channel_id, guild_id, snapshot));
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const HOST: UserId = UserId::from_u64(1);
    const GUEST: UserId = UserId::from_u64(2);
    const OTHER: UserId = UserId::from_u64(3);
    const VIDEO: &str = "https://youtu.be/dQw4w9WgXcQ";
    const SECOND: &str = "aqz-KE-bpKQ";

    fn session() -> WatchSession {
        WatchSession::new(
            ChannelId::from_u64(10),
            Some(GuildId::from_u64(20)),
            HOST,
            false,
            1_000,
        )
    }

    fn current(session: &WatchSession) -> Option<(u64, &str)> {
        session
            .state
            .current
            .as_ref()
            .map(|video| (video.entry_id, video.video_id.as_str()))
    }

    #[test]
    fn the_first_video_starts_playing_and_the_next_ones_queue_up() {
        let mut watch = session();
        assert_eq!(watch.enqueue(GUEST, VIDEO, 2_000), Ok(Change::Updated));
        assert_eq!(current(&watch), Some((1, "dQw4w9WgXcQ")));
        assert!(watch.state.playing);
        assert_eq!(watch.state.position_secs, 0.0);
        assert_eq!(watch.state.updated_at_ms, 2_000);
        assert_eq!(watch.enqueue(GUEST, SECOND, 3_000), Ok(Change::Updated));
        assert_eq!(watch.state.queue.len(), 1);
        assert_eq!(watch.state.revision, 3);
        assert_eq!(
            watch.enqueue(GUEST, "https://evil.example/x", 3_000),
            Err(WatchRefusal::InvalidVideo)
        );
    }

    #[test]
    fn only_the_host_controls_playback_until_control_is_shared() {
        let mut watch = session();
        watch.enqueue(HOST, VIDEO, 1_000).expect("video");
        let pause = WatchCommand::Pause {
            entry_id: 1,
            position_secs: 42.5,
        };
        assert_eq!(
            watch.apply(GUEST, &pause, 5_000, &[HOST, GUEST]),
            Err(WatchRefusal::NotController)
        );
        assert_eq!(
            watch.apply(HOST, &pause, 5_000, &[HOST, GUEST]),
            Ok(Change::Updated)
        );
        assert!(!watch.state.playing);
        assert_eq!(watch.state.position_at(60_000), 42.5);
        let share = WatchCommand::SetShared {
            shared_control: true,
        };
        assert_eq!(
            watch.apply(GUEST, &share, 6_000, &[HOST, GUEST]),
            Err(WatchRefusal::NotHost)
        );
        watch
            .apply(HOST, &share, 6_000, &[HOST, GUEST])
            .expect("shared");
        let play = WatchCommand::Play {
            entry_id: 1,
            position_secs: 42.5,
            duration_secs: Some(213.0),
        };
        assert_eq!(
            watch.apply(GUEST, &play, 7_000, &[HOST, GUEST]),
            Ok(Change::Updated)
        );
        assert!(watch.state.playing);
        assert_eq!(watch.state.position_at(9_000), 44.5);
        assert_eq!(watch.state.duration_secs, Some(213.0));
        let stale = WatchCommand::Seek {
            entry_id: 9,
            position_secs: 1.0,
        };
        assert_eq!(
            watch.apply(GUEST, &stale, 7_000, &[HOST, GUEST]),
            Err(WatchRefusal::UnknownEntry)
        );
        let wild = WatchCommand::Seek {
            entry_id: 1,
            position_secs: f64::NAN,
        };
        assert_eq!(
            watch.apply(HOST, &wild, 7_000, &[HOST, GUEST]),
            Err(WatchRefusal::InvalidPosition)
        );
    }

    #[test]
    fn two_reports_of_the_same_end_advance_the_queue_only_once() {
        let mut watch = session();
        watch.enqueue(HOST, VIDEO, 0).expect("first");
        watch.enqueue(HOST, SECOND, 0).expect("second");
        let ended = WatchCommand::Ended { entry_id: 1 };
        assert_eq!(
            watch.apply(HOST, &ended, 10_000, &[HOST, GUEST]),
            Ok(Change::Updated)
        );
        assert_eq!(current(&watch), Some((2, SECOND)));
        assert_eq!(
            watch.apply(GUEST, &ended, 10_100, &[HOST, GUEST]),
            Ok(Change::Unchanged)
        );
        assert_eq!(current(&watch), Some((2, SECOND)));
        let early = WatchCommand::Ended { entry_id: 2 };
        assert_eq!(
            watch.apply(GUEST, &early, 11_000, &[HOST, GUEST]),
            Ok(Change::Unchanged)
        );
        let play = WatchCommand::Play {
            entry_id: 2,
            position_secs: 0.0,
            duration_secs: Some(30.0),
        };
        watch
            .apply(HOST, &play, 11_000, &[HOST, GUEST])
            .expect("duration");
        assert_eq!(
            watch.apply(GUEST, &early, 37_000, &[HOST, GUEST]),
            Ok(Change::Updated)
        );
        assert_eq!(watch.state.current, None);
        assert!(!watch.state.playing);
    }

    #[test]
    fn queue_entries_can_be_removed_by_their_author_or_a_controller() {
        let mut watch = session();
        watch.enqueue(HOST, VIDEO, 0).expect("current");
        watch.enqueue(GUEST, SECOND, 0).expect("guest entry");
        watch.enqueue(OTHER, VIDEO, 0).expect("other entry");
        let remove_other = WatchCommand::Remove { entry_id: 3 };
        assert_eq!(
            watch.apply(GUEST, &remove_other, 0, &[HOST, GUEST, OTHER]),
            Err(WatchRefusal::NotController)
        );
        let remove_own = WatchCommand::Remove { entry_id: 2 };
        assert_eq!(
            watch.apply(GUEST, &remove_own, 0, &[HOST, GUEST, OTHER]),
            Ok(Change::Updated)
        );
        assert_eq!(
            watch.apply(HOST, &remove_other, 0, &[HOST, GUEST, OTHER]),
            Ok(Change::Updated)
        );
        assert!(watch.state.queue.is_empty());
        for index in 0..WATCH_QUEUE_PER_USER {
            watch
                .enqueue(GUEST, SECOND, index as u64)
                .expect("within quota");
        }
        assert_eq!(
            watch.enqueue(GUEST, SECOND, 0),
            Err(WatchRefusal::QueueFull)
        );
    }

    #[test]
    fn hosting_moves_only_to_someone_present_and_keeps_the_position() {
        let mut watch = session();
        watch.enqueue(HOST, VIDEO, 1_000).expect("video");
        let away = WatchCommand::Transfer { host_id: OTHER };
        assert_eq!(
            watch.apply(HOST, &away, 2_000, &[HOST, GUEST]),
            Err(WatchRefusal::UnknownHost)
        );
        let transfer = WatchCommand::Transfer { host_id: GUEST };
        assert_eq!(
            watch.apply(HOST, &transfer, 4_000, &[HOST, GUEST]),
            Ok(Change::Updated)
        );
        assert_eq!(watch.state.host_id, GUEST);
        assert_eq!(watch.state.position_secs, 3.0);
        assert_eq!(watch.state.position_at(5_000), 4.0);
        assert_eq!(watch.reassign(GUEST, 6_000), Change::Unchanged);
        assert_eq!(
            watch.apply(HOST, &WatchCommand::Stop, 6_000, &[HOST, GUEST]),
            Err(WatchRefusal::NotHost)
        );
        assert_eq!(
            watch.apply(GUEST, &WatchCommand::Stop, 6_000, &[HOST, GUEST]),
            Ok(Change::Stopped)
        );
        let title = WatchCommand::Title {
            entry_id: 1,
            title: "  Never Gonna\nGive You Up ".into(),
        };
        assert_eq!(
            watch.apply(GUEST, &title, 7_000, &[GUEST]),
            Ok(Change::Updated)
        );
        assert_eq!(
            watch
                .state
                .current
                .as_ref()
                .and_then(|video| video.title.as_deref()),
            Some("Never Gonna Give You Up")
        );
        assert_eq!(
            watch.apply(GUEST, &title, 8_000, &[GUEST]),
            Ok(Change::Unchanged)
        );
    }
}
