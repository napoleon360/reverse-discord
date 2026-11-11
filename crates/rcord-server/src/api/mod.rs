pub mod auth;
pub mod channels;
pub mod dms;
pub mod friends;
pub mod guilds;
pub mod invites;
pub mod messages;
pub mod reactions;
pub mod roles;
pub mod search;
pub mod uploads;
pub mod users;
pub mod voice;

use crate::state::AppState;
use axum::extract::DefaultBodyLimit;
use axum::routing::{get, post};
use axum::Router;

pub fn router() -> Router<AppState> {
    Router::new()
        .route("/auth/register", post(auth::register))
        .route("/auth/login", post(auth::login))
        .route("/auth/logout", post(auth::logout))
        .route("/users/me", get(users::me).patch(users::update_me))
        .route("/users/{user_id}", get(users::get))
        .route("/guilds", get(guilds::list).post(guilds::create))
        .route("/guilds/{guild_id}", get(guilds::get))
        .route("/guilds/{guild_id}/members", get(guilds::members))
        .route(
            "/guilds/{guild_id}/channels",
            get(channels::list).post(channels::create),
        )
        .route(
            "/channels/{channel_id}/messages",
            get(messages::list).post(messages::create),
        )
        .route(
            "/channels/{channel_id}/messages/{message_id}",
            axum::routing::patch(messages::edit).delete(messages::delete),
        )
        .route(
            "/channels/{channel_id}/messages/{message_id}/attachments",
            get(uploads::list),
        )
        .route("/guilds/{guild_id}/invites", post(invites::create))
        .route("/invites/{code}", post(invites::join))
        .route(
            "/uploads",
            post(uploads::upload).layer(DefaultBodyLimit::max(uploads::MAX_REQUEST_BYTES)),
        )
        .route("/attachments/{attachment_id}", get(uploads::download))
        .route("/voice/join", post(voice::join))
        .route("/voice/leave", post(voice::leave))
}
