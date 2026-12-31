pub mod account;
pub mod activities;
pub mod activity_apps;
pub mod activity_stats;
pub mod admin;
pub mod admission;
pub mod announcements;
pub mod app_media;
pub mod applications;
pub mod arrivals;
pub mod audit;
pub mod auth;
mod automation_engine;
pub mod automations;
pub mod automod;
pub mod automod_ai;
#[cfg(test)]
mod bench;
pub mod bookmarks;
pub mod boosts;
pub mod bot_files;
pub mod channel_prefs;
pub mod channels;
pub mod chess_exercises;
pub mod chess_review;
pub mod close_friends;
pub mod connections;
pub mod decorations;
mod deletions;
pub mod discovery;
pub mod dms;
pub mod e2ee;
pub mod e2ee_devices;
pub mod email;
pub mod embeds;
pub mod emojis;
pub mod export_stream;
pub mod family;
pub mod feeds;
pub mod forums;
pub mod forwards;
pub mod friends;
pub mod full_profile;
pub mod gateway_bot;
pub mod gif_library;
pub mod gifs;
pub mod guide;
pub mod guild_events;
pub mod guilds;
pub mod ignores;
pub mod inbox;
pub mod insights;
pub mod instance_ai;
pub mod interactions;
pub mod invites;
pub mod keybinds;
mod layouts;
pub mod marketplace;
pub(crate) mod mention_scan;
mod mentions;
pub mod message_requests;
pub mod messages;
pub mod moderation;
pub mod notices;
pub mod oauth2;
pub mod onboarding;
pub mod online_alerts;
pub mod passkeys;
pub mod personal_apps;
pub mod polls;
pub mod preferences;
pub mod profile_media;
pub mod profiles;
mod public_page;
pub mod public_web;
pub mod push;
pub mod qr_login;
pub mod raid;
pub mod reactions;
pub mod read_states;
pub mod reminders;
pub mod role_preview;
pub mod roles;
pub mod safety;
pub mod saved_notes;
pub mod scheduled;
pub mod screening;
pub mod search;
pub mod security;
pub mod sounds;
pub mod stage;
pub mod status;
pub mod stickers;
pub mod stream_previews;
pub mod summaries;
pub mod system_announcements;
pub mod tags;
pub mod templates;
pub mod threads;
mod unseen;
pub mod upload_sessions;
pub mod uploads;
pub mod username;
pub mod users;
pub mod vanity;
pub mod voice;
pub mod voice_channels;
pub mod voice_invites;
pub mod watch;
pub mod webhooks;
pub mod whiteboard;

use crate::state::AppState;
use axum::extract::DefaultBodyLimit;
use axum::routing::{delete, get, patch, post, put};
use axum::Router;

pub fn router() -> Router<AppState> {
    Router::new()
        .route("/auth/register", post(auth::register))
        .route("/auth/login", post(auth::login))
        .route("/auth/logout", post(auth::logout))
        .route("/auth/refresh", post(auth::refresh))
        .route("/auth/sudo", get(auth::sudo_status).post(auth::sudo))
        .route("/users/me", get(users::me).patch(users::update_me))
        .route("/users/{user_id}", get(users::get))
        .route("/users/{user_id}/profile", get(users::get))
        .route("/users/{user_id}/note", put(users::set_note))
        .route("/users/{user_id}/mutuals", get(users::mutuals))
        .route("/guilds", get(guilds::list).post(guilds::create))
        .route(
            "/guilds/{guild_id}",
            get(guilds::get)
                .patch(guilds::update)
                .delete(guilds::remove),
        )
        .route("/guilds/{guild_id}/owner", put(guilds::transfer))
        .route("/guilds/{guild_id}/members", get(guilds::members))
        .route("/guilds/{guild_id}/counts", get(guilds::counts))
        .route(
            "/guilds/{guild_id}/members/{user_id}/activities",
            get(guilds::member_activities),
        )
        .route("/guilds/{guild_id}/members/me", delete(guilds::leave))
        .route(
            "/guilds/{guild_id}/channels",
            get(channels::list)
                .post(channels::create)
                .patch(channels::reorder),
        )
        .route(
            "/channels/{channel_id}",
            get(channels::show)
                .patch(channels::update)
                .delete(channels::remove),
        )
        .route(
            "/channels/{channel_id}/messages",
            get(messages::list)
                .post(messages::create)
                .layer(DefaultBodyLimit::max(uploads::MAX_REQUEST_BYTES)),
        )
        .route(
            "/channels/{channel_id}/messages/{message_id}",
            get(messages::show)
                .patch(messages::edit)
                .delete(messages::delete)
                .layer(DefaultBodyLimit::max(uploads::MAX_REQUEST_BYTES)),
        )
        .route(
            "/channels/{channel_id}/messages/{message_id}/attachments",
            get(uploads::list),
        )
        .route("/channels/{channel_id}/typing", post(messages::typing))
        .route(
            "/guilds/{guild_id}/invites",
            get(invites::list).post(invites::create),
        )
        .route("/guilds/{guild_id}/invites/{code}", delete(invites::revoke))
        .route("/invites/{code}", get(invites::preview).post(invites::join))
        .route("/invites/{code}/accept", post(invites::join))
        .route(
            "/uploads",
            post(uploads::upload).layer(DefaultBodyLimit::max(uploads::DIRECT_REQUEST_BYTES)),
        )
        .route("/uploads/limits", get(upload_sessions::limits))
        .route(
            "/uploads/sessions",
            get(upload_sessions::list).post(upload_sessions::create),
        )
        .route(
            "/uploads/sessions/{session_id}",
            get(upload_sessions::show).delete(upload_sessions::cancel),
        )
        .route(
            "/uploads/sessions/{session_id}/chunks/{index}",
            put(upload_sessions::put_chunk)
                .layer(DefaultBodyLimit::max(upload_sessions::CHUNK_REQUEST_BYTES)),
        )
        .route(
            "/uploads/sessions/{session_id}/complete",
            post(upload_sessions::complete),
        )
        .route(
            "/uploads/{attachment_id}",
            delete(uploads::cancel).patch(uploads::update),
        )
        .route(
            "/attachments/{attachment_id}",
            get(uploads::download_authenticated),
        )
        .route(
            "/attachments/{attachment_id}/download",
            get(uploads::download),
        )
        .route("/voice/join", post(voice::join))
        .route("/voice/leave", post(voice::leave))
        .route("/voice/sfu", post(voice::sfu_offer))
        .route("/voice/sfu/stats", get(voice::sfu_stats))
        .route("/voice/token", post(voice::probe_token))
        .route("/voice/state", patch(voice::stream))
        .route("/voice/agreements", post(voice::agreements))
        .route(
            "/guilds/{guild_id}/voice-states/{user_id}",
            patch(voice::moderate),
        )
}
