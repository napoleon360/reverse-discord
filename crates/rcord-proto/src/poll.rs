use crate::ids::{ChannelId, GuildId, MessageId, UserId};
use serde::{Deserialize, Serialize};

pub const POLL_VOTE_UPDATE: &str = "POLL_VOTE_UPDATE";
pub const POLL_QUESTION_MAX_CHARS: usize = 300;
pub const POLL_ANSWER_MAX_CHARS: usize = 55;
pub const POLL_ANSWERS_MIN: usize = 2;
pub const POLL_ANSWERS_MAX: usize = 10;

pub type AnswerId = u8;

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct CreatePollRequest {
    pub question: String,
    pub answers: Vec<String>,
    #[serde(default)]
    pub allow_multiselect: bool,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct PollAnswer {
    pub answer_id: AnswerId,
    pub text: String,
    #[serde(default)]
    pub votes: u32,
    #[serde(default)]
    pub me_voted: bool,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Poll {
    pub question: String,
    pub answers: Vec<PollAnswer>,
    #[serde(default)]
    pub allow_multiselect: bool,
    #[serde(default)]
    pub voters: u32,
}

impl Poll {
    pub fn fresh(question: String, answers: Vec<String>, allow_multiselect: bool) -> Self {
        Self {
            question,
            answers: answers
                .into_iter()
                .zip(1..)
                .map(|(text, answer_id)| PollAnswer {
                    answer_id,
                    text,
                    votes: 0,
                    me_voted: false,
                })
                .collect(),
            allow_multiselect,
            voters: 0,
        }
    }

    pub fn knows(&self, answer_id: AnswerId) -> bool {
        self.answers
            .iter()
            .any(|answer| answer.answer_id == answer_id)
    }

    pub fn tallies(&self) -> Vec<PollTally> {
        self.answers
            .iter()
            .map(|answer| PollTally {
                answer_id: answer.answer_id,
                votes: answer.votes,
            })
            .collect()
    }
}

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct PollVoteRequest {
    #[serde(default)]
    pub answer_ids: Vec<AnswerId>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct PollTally {
    pub answer_id: AnswerId,
    pub votes: u32,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct PollVoteUpdateEvent {
    pub message_id: MessageId,
    #[serde(default)]
    pub guild_id: Option<GuildId>,
    #[serde(default)]
    pub channel_id: Option<ChannelId>,
    #[serde(default)]
    pub dm_id: Option<ChannelId>,
    pub user_id: UserId,
    pub answer_ids: Vec<AnswerId>,
    pub tallies: Vec<PollTally>,
    pub voters: u32,
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn fresh_polls_number_their_answers_from_one() {
        let poll = Poll::fresh("Pizza ?".into(), vec!["Oui".into(), "Non".into()], false);
        assert_eq!(poll.answers[0].answer_id, 1);
        assert_eq!(poll.answers[1].answer_id, 2);
        assert!(poll.knows(2));
        assert!(!poll.knows(0));
        assert!(!poll.knows(3));
        assert_eq!(
            poll.tallies(),
            vec![
                PollTally {
                    answer_id: 1,
                    votes: 0
                },
                PollTally {
                    answer_id: 2,
                    votes: 0
                }
            ]
        );
    }

    #[test]
    fn poll_bodies_have_stable_json_shapes() {
        let request: CreatePollRequest = serde_json::from_value(json!({
            "question": "Quand ?",
            "answers": ["Lundi", "Mardi"]
        }))
        .expect("poll request");
        assert!(!request.allow_multiselect);
        let vote: PollVoteRequest = serde_json::from_value(json!({})).expect("empty vote");
        assert!(vote.answer_ids.is_empty());
        let event = PollVoteUpdateEvent {
            message_id: MessageId::from_u64(9),
            guild_id: None,
            channel_id: None,
            dm_id: Some(ChannelId::from_u64(4)),
            user_id: UserId::from_u64(2),
            answer_ids: vec![1],
            tallies: vec![PollTally {
                answer_id: 1,
                votes: 1,
            }],
            voters: 1,
        };
        assert_eq!(
            serde_json::to_value(&event).expect("event"),
            json!({
                "message_id": "9",
                "guild_id": null,
                "channel_id": null,
                "dm_id": "4",
                "user_id": "2",
                "answer_ids": [1],
                "tallies": [{ "answer_id": 1, "votes": 1 }],
                "voters": 1
            })
        );
    }
}
