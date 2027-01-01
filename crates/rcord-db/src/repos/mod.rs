pub mod activity_apps;
pub mod activity_results;
pub mod activity_stats;
pub mod activity_time;
pub mod admission;
pub mod applications;
pub mod attachments;
pub mod automations;
pub mod automod;
pub mod bookmarks;
pub mod boosts;
pub mod channel_prefs;
pub mod channels;
pub mod chat;
pub mod chess_exercises;
pub mod chess_reviews;
pub mod close_friends;
pub mod connections;
pub mod decorations;
pub mod devices;
pub mod discovery;
pub mod dm_apps;
pub mod dms;
pub mod e2ee_devices;
pub mod e2ee_keys;
pub mod emails;
pub mod emojis;
pub mod entrance;
pub mod ephemeral;
pub mod erasing;
pub mod export;
pub mod family;
pub mod feeds;
pub mod follows;
pub mod forums;
pub mod friends;
pub mod full_profile;
pub mod gif_library;
pub mod guides;
pub mod guild_events;
pub mod guilds;
pub mod ignores;
pub mod inbox;
pub mod insights;
pub mod instance;
pub mod invites;
pub mod keybinds;
pub mod link_previews;
pub mod lockouts;
pub mod marketplace;
pub mod mentions;
pub mod message_apps;
pub mod message_requests;
pub mod messages;
pub mod moderation;
pub mod notes;
pub mod notices;
pub mod oauth;
pub mod official_bot;
pub mod onboarding;
pub mod online_alerts;
pub mod passkeys;
pub mod polls;
pub mod preferences;
pub mod profiles;
pub mod public_web;
pub mod push;
pub mod qr_logins;
pub mod reactions;
pub mod read_states;
pub mod reminders;
pub mod retention;
pub mod roles;
pub mod safety;
pub mod scheduled;
pub mod screening;
pub mod search;
pub mod security;
pub mod security_log;
pub mod sessions;
pub mod sounds;
pub mod stage;
pub mod summaries;
pub mod system;
pub mod tags;
pub mod temp_voice;
pub mod templates;
pub mod threads;
pub mod throttle;
pub mod upload_sessions;
pub mod user_apps;
pub mod users;
pub mod vanities;
pub mod voice;
pub mod voice_places;
pub mod voice_rights;
pub mod webhooks;

#[cfg(test)]
mod cosmetics_tests;
#[cfg(test)]
mod database_tests;
#[cfg(test)]
mod erasing_tests;
#[cfg(test)]
mod j13_tests;
#[cfg(test)]
mod j15_tests;
#[cfg(test)]
mod j18_tests;
#[cfg(test)]
mod j19_tests;
#[cfg(test)]
mod j20_tests;
#[cfg(test)]
mod j22_tests;
#[cfg(test)]
mod j23_tests;
#[cfg(test)]
mod j26_tests;
#[cfg(test)]
mod j27_tests;
#[cfg(test)]
mod j28_tests;
#[cfg(test)]
mod j29_tests;
#[cfg(test)]
mod j30_tests;
#[cfg(test)]
mod j31_tests;
#[cfg(test)]
mod j32_tests;
#[cfg(test)]
mod j33_tests;
#[cfg(test)]
mod j34_system_tests;
#[cfg(test)]
mod j34_tests;
#[cfg(test)]
mod j35_tests;
#[cfg(test)]
mod j36_tests;
#[cfg(test)]
mod j37_tests;
#[cfg(test)]
mod j38_tests;
#[cfg(test)]
mod j39_tests;
#[cfg(test)]
mod j40_tests;
#[cfg(test)]
mod j42_tests;
#[cfg(test)]
mod j46b_tests;
#[cfg(test)]
mod j47d_tests;
#[cfg(test)]
mod j47e_tests;
#[cfg(test)]
mod j48_tests;
#[cfg(test)]
mod j49_tests;
#[cfg(test)]
mod j50a_tests;
#[cfg(test)]
mod j51d2_tests;
#[cfg(test)]
mod j51d_tests;
#[cfg(test)]
mod j52_tests;
#[cfg(test)]
mod j53a_tests;
#[cfg(test)]
mod j54_tests;
#[cfg(test)]
mod j55_account_tests;
#[cfg(test)]
mod j55_tests;
#[cfg(test)]
mod j55b_tests;
#[cfg(test)]
mod j56_tests;
#[cfg(test)]
mod j57_tests;
#[cfg(test)]
mod j58a_tests;
#[cfg(test)]
mod j58b_tests;
#[cfg(test)]
mod j58c_tests;
#[cfg(test)]
mod j58fixa_tests;
#[cfg(test)]
mod j58hsb_tests;
#[cfg(test)]
mod j58hsc_tests;
#[cfg(test)]
mod j59a_tests;
#[cfg(test)]
mod j59b_tests;
#[cfg(test)]
mod j59hsc_tests;
#[cfg(test)]
mod j61a_tests;
#[cfg(test)]
mod j62b_tests;
#[cfg(test)]
mod j63a_tests;
#[cfg(test)]
mod j63b_tests;
#[cfg(test)]
mod j64a_tests;
#[cfg(test)]
mod j64b_tests;
#[cfg(test)]
mod j65a_tests;
#[cfg(test)]
mod j65b_tests;
#[cfg(test)]
mod j66a_tests;
#[cfg(test)]
mod j66b_tests;
#[cfg(test)]
mod j67a_tests;
#[cfg(test)]
mod lot5_tests;
#[cfg(test)]
mod lot6_leftovers_tests;
#[cfg(test)]
mod lot6_tests;
#[cfg(test)]
mod moderation_tests;
#[cfg(test)]
mod preferences_tests;
#[cfg(test)]
mod r2_tests;
#[cfg(test)]
mod release_tests;
#[cfg(test)]
mod s5_tests;
#[cfg(test)]
mod search_tests;
#[cfg(test)]
mod security_tests;
#[cfg(test)]
mod soundboard_tests;

use rcord_proto::ids::Snowflake;
use sqlx::{Sqlite, SqlitePool, Transaction};

pub(crate) async fn begin_immediate(
    pool: &SqlitePool,
) -> sqlx::Result<Transaction<'static, Sqlite>> {
    pool.begin_with("BEGIN IMMEDIATE").await
}

pub(crate) fn id_list(ids: &[Snowflake]) -> String {
    let joined = ids
        .iter()
        .map(|id| id.as_u64().to_string())
        .collect::<Vec<_>>()
        .join(",");
    format!("[{joined}]")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn id_lists_are_json_arrays_of_integers() {
        assert_eq!(id_list(&[]), "[]");
        assert_eq!(
            id_list(&[Snowflake::from_u64(7), Snowflake::from_u64(u64::MAX >> 1)]),
            "[7,9223372036854775807]"
        );
    }
}
