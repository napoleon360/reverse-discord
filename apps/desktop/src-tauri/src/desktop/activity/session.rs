use serde::Serialize;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum SessionPhase {
    Start,
    End,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct SessionSignal {
    pub phase: SessionPhase,
    pub game: Option<String>,
}

#[derive(Default)]
pub struct GameSession {
    playing: Option<String>,
}

impl GameSession {
    pub fn current(&self) -> Option<&str> {
        self.playing.as_deref()
    }

    pub fn observe(&mut self, enabled: bool, running: Option<&str>) -> Option<SessionSignal> {
        let running = running.filter(|_| enabled);
        match (self.playing.take(), running) {
            (None, None) => None,
            (None, Some(game)) => {
                self.playing = Some(game.to_string());
                Some(SessionSignal {
                    phase: SessionPhase::Start,
                    game: Some(game.to_string()),
                })
            }
            (Some(_), Some(game)) => {
                self.playing = Some(game.to_string());
                None
            }
            (Some(previous), None) => Some(SessionSignal {
                phase: SessionPhase::End,
                game: Some(previous),
            }),
        }
    }
}
