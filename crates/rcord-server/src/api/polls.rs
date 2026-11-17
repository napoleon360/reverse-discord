use super::messages::channel_message;
use super::moderation::require_not_timed_out;
use super::roles::channel_access;
use crate::auth::AuthUser;
use crate::error::{AppError, AppResult};
use crate::gateway::dispatcher::GatewayEvent;
use crate::state::AppState;
use axum::extract::{Path, State};
use axum::routing::put;
use axum::{Json, Router};
use rcord_db::repos::polls;
use rcord_proto::ids::{MessageId, UserId};
use rcord_proto::poll::{
    AnswerId, CreatePollRequest, Poll, PollVoteRequest, PollVoteUpdateEvent, POLL_ANSWERS_MAX,
    POLL_ANSWERS_MIN, POLL_ANSWER_MAX_CHARS, POLL_QUESTION_MAX_CHARS, POLL_VOTE_UPDATE,
};
use std::time::Duration;

const VOTE_LIMIT: u32 = 20;
const VOTE_WINDOW: Duration = Duration::from_secs(10);

pub(super) fn validated_poll(request: &CreatePollRequest) -> AppResult<Poll> {
    let question = request.question.trim();
    if !(1..=POLL_QUESTION_MAX_CHARS).contains(&question.chars().count()) {
        return Err(AppError::BadRequest(format!(
            "poll question must contain between 1 and {POLL_QUESTION_MAX_CHARS} characters"
        )));
    }
    if !(POLL_ANSWERS_MIN..=POLL_ANSWERS_MAX).contains(&request.answers.len()) {
        return Err(AppError::BadRequest(format!(
            "a poll needs between {POLL_ANSWERS_MIN} and {POLL_ANSWERS_MAX} answers"
        )));
    }
    let mut answers: Vec<String> = Vec::with_capacity(request.answers.len());
    for raw in &request.answers {
        let answer = raw.trim();
        if !(1..=POLL_ANSWER_MAX_CHARS).contains(&answer.chars().count()) {
            return Err(AppError::BadRequest(format!(
                "each poll answer must contain between 1 and {POLL_ANSWER_MAX_CHARS} characters"
            )));
        }
        if answers.iter().any(|known| known == answer) {
            return Err(AppError::BadRequest("poll answers must be distinct".into()));
        }
        answers.push(answer.to_string());
    }
    Ok(Poll::fresh(
        question.to_string(),
        answers,
        request.allow_multiselect,
    ))
}

pub(super) fn validated_choice(poll: &Poll, requested: &[AnswerId]) -> AppResult<Vec<AnswerId>> {
    let mut chosen: Vec<AnswerId> = Vec::with_capacity(requested.len());
    for answer_id in requested {
        if !poll.knows(*answer_id) {
            return Err(AppError::BadRequest(
                "answer_ids must name answers of this poll".into(),
            ));
        }
        if !chosen.contains(answer_id) {
            chosen.push(*answer_id);
        }
    }
    if chosen.len() > 1 && !poll.allow_multiselect {
        return Err(AppError::BadRequest(
            "this poll accepts a single answer".into(),
        ));
    }
    chosen.sort_unstable();
    Ok(chosen)
}

pub(super) fn throttle_votes(state: &AppState, user_id: UserId) -> AppResult<()> {
    state.throttle(&format!("poll-vote:{user_id}"), VOTE_LIMIT, VOTE_WINDOW)
}

pub(super) struct Ballot {
    pub poll: Poll,
    pub event: PollVoteUpdateEvent,
}

pub(super) async fn cast(
    state: &AppState,
    message_id: MessageId,
    user_id: UserId,
    request: &PollVoteRequest,
) -> AppResult<Ballot> {
    let poll = polls::get(&state.db.pool, message_id, user_id)
        .await?
        .ok_or(AppError::NotFound)?;
    let chosen = validated_choice(&poll, &request.answer_ids)?;
    polls::vote(&state.db.pool, message_id, user_id, &chosen).await?;
    let poll = polls::get(&state.db.pool, message_id, user_id)
        .await?
        .ok_or(AppError::NotFound)?;
    let event = PollVoteUpdateEvent {
        message_id,
        guild_id: None,
        channel_id: None,
        dm_id: None,
        user_id,
        answer_ids: chosen,
        tallies: poll.tallies(),
        voters: poll.voters,
    };
    Ok(Ballot { poll, event })
}

pub fn routes() -> Router<AppState> {
    Router::new().route(
        "/channels/{channel_id}/messages/{message_id}/poll/votes",
        put(vote),
    )
}

pub async fn vote(
    State(state): State<AppState>,
    user: AuthUser,
    Path((channel_id, message_id)): Path<(u64, u64)>,
    Json(body): Json<PollVoteRequest>,
) -> AppResult<Json<Poll>> {
    throttle_votes(&state, user.id)?;
    let access = channel_access(&state, channel_id, user.id).await?;
    require_not_timed_out(&state, access.channel.guild_id, user.id).await?;
    let message = channel_message(&state, &access.channel, message_id).await?;
    let Ballot { poll, event } = cast(&state, message.id, user.id, &body).await?;
    let event = PollVoteUpdateEvent {
        guild_id: Some(access.channel.guild_id),
        channel_id: Some(access.channel.id),
        ..event
    };
    let _ = state.events.send(GatewayEvent::channel(
        access.channel.guild_id,
        access.channel.id,
        POLL_VOTE_UPDATE,
        GatewayEvent::payload(&event),
    ));
    Ok(Json(poll))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn request(question: &str, answers: &[&str], allow_multiselect: bool) -> CreatePollRequest {
        CreatePollRequest {
            question: question.into(),
            answers: answers.iter().map(|answer| answer.to_string()).collect(),
            allow_multiselect,
        }
    }

    #[test]
    fn polls_are_trimmed_bounded_and_distinct() {
        let poll = validated_poll(&request("  Où ?  ", &[" Ici ", "Là"], false)).expect("valid");
        assert_eq!(poll.question, "Où ?");
        assert_eq!(poll.answers[0].text, "Ici");
        assert_eq!(poll.answers[1].answer_id, 2);
        for refused in [
            request("   ", &["a", "b"], false),
            request(&"q".repeat(POLL_QUESTION_MAX_CHARS + 1), &["a", "b"], false),
            request("q", &["seul"], false),
            request("q", &["a"; POLL_ANSWERS_MAX + 1], false),
            request("q", &["a", " "], false),
            request("q", &["a", &"é".repeat(POLL_ANSWER_MAX_CHARS + 1)], false),
            request("q", &["même", " même "], false),
        ] {
            assert!(matches!(
                validated_poll(&refused),
                Err(AppError::BadRequest(_))
            ));
        }
        let long = validated_poll(&request(
            &"é".repeat(POLL_QUESTION_MAX_CHARS),
            &[&"a".repeat(POLL_ANSWER_MAX_CHARS), "b"],
            true,
        ))
        .expect("limits included");
        assert!(long.allow_multiselect);
    }

    #[test]
    fn choices_name_known_answers_and_respect_the_single_choice_rule() {
        let single = validated_poll(&request("q", &["a", "b", "c"], false)).expect("single");
        assert_eq!(validated_choice(&single, &[2]).expect("one"), vec![2]);
        assert_eq!(
            validated_choice(&single, &[2, 2]).expect("duplicate"),
            vec![2]
        );
        assert!(validated_choice(&single, &[]).expect("withdraw").is_empty());
        assert!(matches!(
            validated_choice(&single, &[1, 3]),
            Err(AppError::BadRequest(_))
        ));
        assert!(matches!(
            validated_choice(&single, &[4]),
            Err(AppError::BadRequest(_))
        ));
        assert!(matches!(
            validated_choice(&single, &[0]),
            Err(AppError::BadRequest(_))
        ));
        let multi = validated_poll(&request("q", &["a", "b", "c"], true)).expect("multi");
        assert_eq!(validated_choice(&multi, &[3, 1]).expect("many"), vec![1, 3]);
    }
}
