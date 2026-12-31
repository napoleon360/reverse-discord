use super::mention_scan::{self, Spot, SpotKind};
use crate::error::AppResult;
use crate::gateway::presence;
use crate::state::AppState;
use rcord_db::repos::{mentions, roles};
use rcord_proto::ids::{RoleId, UserId};
use rcord_proto::layout::TEXT_BREAK;
use rcord_proto::rest::{Channel, Role, User};
use rcord_proto::social::DmChannel;
use rcord_proto::Permissions;
use std::collections::{HashMap, HashSet};

const USERNAME_MAX_CHARS: usize = 32;
const USERNAME_MIN_CHARS: usize = 2;
const USERNAME_MIN_UNITS: usize = 2;
const MAX_CANDIDATES: usize = 100;
const BROADCAST_NAMES: [&str; 2] = ["everyone", "here"];

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub(super) struct Candidates {
    pub names: Vec<String>,
    pub user_ids: Vec<UserId>,
    pub possible: bool,
}

#[derive(Clone, Debug, Default)]
pub(super) struct Directory {
    users: HashMap<String, UserId>,
    user_ids: HashSet<UserId>,
    roles: Vec<(String, RoleId)>,
    role_ids: HashSet<RoleId>,
    everyone_role: Option<RoleId>,
    allow_everyone: bool,
    identifiers_only: bool,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Naming {
    Names,
    Identifiers,
}

impl Naming {
    pub fn of(launcher: Option<UserId>) -> Self {
        match launcher {
            Some(_) => Self::Identifiers,
            None => Self::Names,
        }
    }
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub(super) struct Resolved {
    pub content: String,
    pub user_ids: Vec<UserId>,
    pub role_ids: Vec<RoleId>,
    pub everyone: bool,
    pub here: bool,
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub(super) struct Mentions {
    pub content: String,
    pub users: Vec<User>,
    pub role_ids: Vec<RoleId>,
    pub everyone: bool,
    pub here: bool,
}

impl Mentions {
    fn plain(content: &str) -> Self {
        Self {
            content: content.to_string(),
            ..Self::default()
        }
    }

    pub fn mention_everyone(&self) -> bool {
        self.everyone || self.here
    }

    pub fn counted(&self, naming: Naming) -> usize {
        match naming {
            Naming::Names => {
                self.users.len() + self.role_ids.len() + usize::from(self.mention_everyone())
            }
            Naming::Identifiers => written(&self.content),
        }
    }
}

fn spots_in(content: &str) -> Vec<Spot> {
    let mut start = 0;
    let mut found = Vec::new();
    for block in content.split(TEXT_BREAK) {
        found.extend(
            mention_scan::live_spots(block)
                .into_iter()
                .map(|spot| Spot {
                    bytes: spot.bytes.start + start..spot.bytes.end + start,
                    ..spot
                }),
        );
        start += block.len() + TEXT_BREAK.len_utf8();
    }
    found
}

fn written(content: &str) -> usize {
    let mut people: Vec<UserId> = Vec::new();
    let mut roles: Vec<RoleId> = Vec::new();
    let mut everyone = false;
    for spot in spots_in(content) {
        let text = &content[spot.bytes];
        match spot.kind {
            SpotKind::User => {
                if let Some(id) = token_id(text, "<@") {
                    push_unique(&mut people, id);
                }
            }
            SpotKind::Role => {
                if let Some(id) = token_id(text, "<@&") {
                    push_unique(&mut roles, id);
                }
            }
            SpotKind::Everyone | SpotKind::Here => everyone = true,
            SpotKind::At | SpotKind::Channel => {}
        }
    }
    people.len() + roles.len() + usize::from(everyone)
}

impl Directory {
    pub fn new(members: &[User], listed: &[Role], allow_everyone: bool) -> Self {
        let mut roles: Vec<(String, RoleId)> = listed
            .iter()
            .filter(|role| !role.is_everyone())
            .filter(|role| allow_everyone || role.mentionable)
            .map(|role| (role.name.clone(), role.id))
            .filter(|(name, _)| !name.is_empty())
            .collect();
        roles.sort_by(|left, right| {
            right
                .0
                .encode_utf16()
                .count()
                .cmp(&left.0.encode_utf16().count())
                .then(left.1.cmp(&right.1))
        });
        Self {
            users: members
                .iter()
                .map(|member| (member.username.to_lowercase(), member.id))
                .collect(),
            user_ids: members.iter().map(|member| member.id).collect(),
            role_ids: roles.iter().map(|(_, id)| *id).collect(),
            roles,
            everyone_role: listed
                .iter()
                .find(|role| role.is_everyone())
                .map(|role| role.id),
            allow_everyone,
            identifiers_only: false,
        }
    }

    pub fn read_as(self, naming: Naming) -> Self {
        Self {
            identifiers_only: naming == Naming::Identifiers,
            ..self
        }
    }

    fn role_at(&self, after: &str) -> Option<(RoleId, usize)> {
        self.roles
            .iter()
            .find_map(|(name, id)| starts_with_name(after, name).map(|length| (*id, length)))
    }

    fn user_at(&self, after: &str) -> Option<(UserId, usize)> {
        let mut name = username_run(after);
        while name.encode_utf16().count() >= USERNAME_MIN_UNITS {
            if let Some(id) = self.users.get(&name.to_lowercase()) {
                return Some((*id, name.len()));
            }
            name = trimmed(name)?;
        }
        None
    }

    fn named(&self, after: &str) -> Option<(String, usize)> {
        if BROADCAST_NAMES
            .iter()
            .any(|keyword| starts_with_name(after, keyword).is_some())
        {
            return None;
        }
        if let Some((id, length)) = self.role_at(after) {
            return Some((format!("<@&{id}>"), length));
        }
        self.user_at(after)
            .map(|(id, length)| (format!("<@{id}>"), length))
    }
}

fn starts_with_name(after: &str, name: &str) -> Option<usize> {
    let wanted = name.encode_utf16().count();
    if wanted == 0 {
        return None;
    }
    let mut taken = 0;
    let mut length = 0;
    for character in after.chars() {
        if taken >= wanted {
            break;
        }
        taken += character.len_utf16();
        length += character.len_utf8();
    }
    if taken != wanted || after[..length].to_lowercase() != name.to_lowercase() {
        return None;
    }
    let bounded = !after[length..]
        .chars()
        .next()
        .is_some_and(|next| mention_scan::word_unit(next) || next == '~');
    bounded.then_some(length)
}

fn is_username_char(c: char) -> bool {
    mention_scan::word_char(c) || matches!(c, '-' | '.' | '~')
}

fn username_run(after: &str) -> &str {
    let end = after
        .char_indices()
        .take(USERNAME_MAX_CHARS)
        .take_while(|(_, c)| is_username_char(*c))
        .last()
        .map_or(0, |(index, c)| index + c.len_utf8());
    let run = &after[..end];
    if run.chars().count() < USERNAME_MIN_CHARS {
        return "";
    }
    run
}

fn trimmed(name: &str) -> Option<&str> {
    name.strip_suffix(['.', '-', '~'])
        .filter(|shorter| !shorter.is_empty())
}

fn token_id(text: &str, prefix: &str) -> Option<rcord_proto::Snowflake> {
    rcord_proto::Snowflake::parse_decimal(text.strip_prefix(prefix)?.strip_suffix('>')?)
}

fn push_unique<T: PartialEq + Copy>(list: &mut Vec<T>, value: T) {
    if !list.contains(&value) && list.len() < MAX_CANDIDATES {
        list.push(value);
    }
}

fn opening_ats(content: &str) -> impl Iterator<Item = Spot> + '_ {
    spots_in(content).into_iter().filter(|spot| {
        spot.kind != SpotKind::At || !mention_scan::previous_is_word(content, spot.bytes.start)
    })
}

pub(super) fn candidates(content: &str) -> Candidates {
    let mut found = Candidates::default();
    if !content.contains('@') {
        return found;
    }
    for spot in opening_ats(content) {
        match spot.kind {
            SpotKind::At => {
                found.possible = true;
                let mut name = username_run(&content[spot.bytes.end..]);
                while name.encode_utf16().count() >= USERNAME_MIN_UNITS
                    && found.names.len() < MAX_CANDIDATES
                {
                    let lowered = name.to_lowercase();
                    if !found.names.contains(&lowered) {
                        found.names.push(lowered);
                    }
                    match trimmed(name) {
                        Some(shorter) => name = shorter,
                        None => break,
                    }
                }
            }
            SpotKind::User => {
                found.possible = true;
                if let Some(id) = token_id(&content[spot.bytes], "<@") {
                    push_unique(&mut found.user_ids, id);
                }
            }
            SpotKind::Role | SpotKind::Everyone | SpotKind::Here => found.possible = true,
            SpotKind::Channel => {}
        }
    }
    found
}

fn rewritten(content: &str, directory: &Directory) -> String {
    let mut out = String::with_capacity(content.len());
    let mut cursor = 0;
    for spot in opening_ats(content) {
        if spot.kind != SpotKind::At || spot.bytes.start < cursor {
            continue;
        }
        let Some((token, length)) = directory.named(&content[spot.bytes.end..]) else {
            continue;
        };
        out.push_str(&content[cursor..spot.bytes.start]);
        out.push_str(&token);
        cursor = spot.bytes.end + length;
    }
    out.push_str(&content[cursor..]);
    out
}

pub(super) fn resolve(content: &str, directory: &Directory) -> Resolved {
    let mut resolved = Resolved {
        content: if directory.identifiers_only {
            content.to_string()
        } else {
            rewritten(content, directory)
        },
        ..Resolved::default()
    };
    for spot in spots_in(&resolved.content) {
        let text = &resolved.content[spot.bytes];
        match spot.kind {
            SpotKind::User => {
                if let Some(id) = token_id(text, "<@").filter(|id| directory.user_ids.contains(id))
                {
                    push_unique(&mut resolved.user_ids, id);
                }
            }
            SpotKind::Role => match token_id(text, "<@&") {
                Some(id) if directory.everyone_role == Some(id) => {
                    resolved.everyone = resolved.everyone || directory.allow_everyone;
                }
                Some(id) if directory.role_ids.contains(&id) => {
                    push_unique(&mut resolved.role_ids, id);
                }
                _ => {}
            },
            SpotKind::Everyone => resolved.everyone = resolved.everyone || directory.allow_everyone,
            SpotKind::Here => resolved.here = resolved.here || directory.allow_everyone,
            SpotKind::At | SpotKind::Channel => {}
        }
    }
    resolved
}

fn mentioned(resolved: Resolved, known: Vec<User>) -> Mentions {
    let users = resolved
        .user_ids
        .iter()
        .filter_map(|id| known.iter().find(|user| user.id == *id).cloned())
        .collect();
    Mentions {
        content: resolved.content,
        users,
        role_ids: resolved.role_ids,
        everyone: resolved.everyone,
        here: resolved.here,
    }
}

pub(super) async fn in_channel(
    state: &AppState,
    channel: &Channel,
    granted: Permissions,
    content: &str,
    naming: Naming,
) -> AppResult<Mentions> {
    let found = candidates(content);
    if !found.possible {
        return Ok(Mentions::plain(content));
    }
    let pool = &state.db.pool;
    let mut known = match naming {
        Naming::Names => mentions::members_named(pool, channel.guild_id, &found.names).await?,
        Naming::Identifiers => Vec::new(),
    };
    for member in mentions::members_among(pool, channel.guild_id, &found.user_ids).await? {
        if !known.iter().any(|existing| existing.id == member.id) {
            known.push(member);
        }
    }
    let listed = roles::list(pool, channel.guild_id).await?;
    let allow_everyone = granted.contains(Permissions::MENTION_EVERYONE);
    let directory = Directory::new(&known, &listed, allow_everyone).read_as(naming);
    Ok(mentioned(resolve(content, &directory), known))
}

pub(super) async fn add_replied(
    state: &AppState,
    guild_id: rcord_proto::ids::GuildId,
    found: &mut Mentions,
    author: UserId,
) -> AppResult<()> {
    if found.users.iter().any(|user| user.id == author) {
        return Ok(());
    }
    let members = mentions::members_among(&state.db.pool, guild_id, &[author]).await?;
    found.users.extend(members);
    Ok(())
}

pub(super) fn add_dm_replied(channel: &DmChannel, found: &mut Mentions, author: UserId) {
    if found.users.iter().any(|user| user.id == author) {
        return;
    }
    if let Some(recipient) = channel.recipients.iter().find(|user| user.id == author) {
        found.users.push(recipient.clone());
    }
}

pub(super) fn in_dm(channel: &DmChannel, content: &str, naming: Naming) -> Mentions {
    if !candidates(content).possible {
        return Mentions::plain(content);
    }
    let directory = Directory::new(&channel.recipients, &[], true).read_as(naming);
    mentioned(resolve(content, &directory), channel.recipients.clone())
}

pub(super) async fn notified(
    state: &AppState,
    channel: &Channel,
    author_id: UserId,
    found: &Mentions,
) -> AppResult<Vec<UserId>> {
    let pool = &state.db.pool;
    let mut targets: Vec<UserId> = found.users.iter().map(|user| user.id).collect();
    targets.extend(mentions::role_holders(pool, channel.guild_id, &found.role_ids).await?);
    if found.mention_everyone() {
        let members = mentions::member_ids(pool, channel.guild_id).await?;
        targets.extend(
            members
                .into_iter()
                .filter(|member| found.everyone || presence::is_connected(*member)),
        );
    }
    targets.sort_unstable();
    targets.dedup();
    targets.retain(|target| *target != author_id);
    Ok(roles::channel_viewers(pool, channel.guild_id, channel.id, &targets).await?)
}

#[cfg(test)]
mod tests {
    use super::*;
    use rcord_proto::ids::GuildId;

    const GUILD: GuildId = GuildId::from_u64(1);
    const ALICE: UserId = UserId::from_u64(10);
    const BOB: UserId = UserId::from_u64(11);
    const JEAN: UserId = UserId::from_u64(12);
    const MODERATORS: RoleId = RoleId::from_u64(20);
    const LEADS: RoleId = RoleId::from_u64(21);
    const CHEFS: RoleId = RoleId::from_u64(22);

    fn role(id: RoleId, name: &str) -> Role {
        Role {
            id,
            name: name.to_string(),
            ..Role::everyone(GUILD)
        }
    }

    fn directory(allow_everyone: bool) -> Directory {
        let members = [
            User::named(ALICE, "Alice"),
            User::named(BOB, "bob"),
            User::named(JEAN, "jean-luc.p"),
        ];
        let roles = [
            role(MODERATORS, "Modérateurs"),
            role(CHEFS, "Chefs"),
            role(LEADS, "Chefs de projet"),
            Role::everyone(GUILD),
        ];
        Directory::new(&members, &roles, allow_everyone)
    }

    #[test]
    fn names_become_canonical_tokens() {
        let resolved = resolve(
            "salut @alice et @BOB, merci @Chefs de projet et @modérateurs !",
            &directory(false),
        );
        assert_eq!(
            resolved.content,
            "salut <@10> et <@11>, merci <@&21> et <@&20> !"
        );
        assert_eq!(resolved.user_ids, [ALICE, BOB]);
        assert_eq!(resolved.role_ids, [LEADS, MODERATORS]);
        assert!(!resolved.everyone);
        assert!(!resolved.here);

        let shorter = resolve("@Chefs seulement, @chefs de rien", &directory(false));
        assert_eq!(shorter.content, "<@&22> seulement, <@&22> de rien");
        assert_eq!(shorter.role_ids, [CHEFS]);
    }

    #[test]
    fn the_answer_of_a_personal_application_never_turns_a_name_into_an_identifier() {
        let content = "@alice @Chefs <@11> <@99> <@&22> @everyone";
        let resolved = resolve(content, &directory(true).read_as(Naming::Identifiers));
        assert_eq!(resolved.content, content);
        assert_eq!(resolved.user_ids, [BOB]);
        assert_eq!(resolved.role_ids, [CHEFS]);
        assert!(resolved.everyone);
        assert_eq!(Naming::of(Some(ALICE)), Naming::Identifiers);
        assert_eq!(Naming::of(None), Naming::Names);
    }

    #[test]
    fn bot_names_with_their_mark_are_mentioned_whole() {
        let bot = UserId::from_u64(13);
        let members = [
            User::named(ALICE, "Alice"),
            User::named(bot, "EchoBot~123456"),
        ];
        let named = Directory::new(
            &members,
            &[role(MODERATORS, "EchoBot"), Role::everyone(GUILD)],
            false,
        );
        let resolved = resolve("merci @EchoBot~123456 et @Alice~", &named);
        assert_eq!(resolved.content, "merci <@13> et <@10>~");
        assert_eq!(resolved.user_ids, [bot, ALICE]);
        assert_eq!(username_run("EchoBot~123456 !"), "EchoBot~123456");
        let dedicated = resolve("@EchoBot, et @EchoBot~123456", &named);
        assert_eq!(dedicated.content, "<@&20>, et <@13>");
    }

    #[test]
    fn trailing_punctuation_is_left_outside_the_mention() {
        let resolved = resolve(
            "@bob. @jean-luc.p. @jean-luc.p- @alice... @bob_",
            &directory(false),
        );
        assert_eq!(resolved.content, "<@11>. <@12>. <@12>- <@10>... @bob_");
        assert_eq!(resolved.user_ids, [BOB, JEAN, ALICE]);
    }

    #[test]
    fn existing_tokens_are_kept_and_only_known_targets_are_listed() {
        let resolved = resolve(
            "<@10> <@99> <@&20> <@&98> <@11> <@10> <#5> <@abc> <@12",
            &directory(false),
        );
        assert_eq!(
            resolved.content,
            "<@10> <@99> <@&20> <@&98> <@11> <@10> <#5> <@abc> <@12"
        );
        assert_eq!(resolved.user_ids, [ALICE, BOB]);
        assert_eq!(resolved.role_ids, [MODERATORS]);
    }

    #[test]
    fn everyone_and_here_need_the_permission() {
        let text = "@everyone et @here, voire <@&1>";
        let refused = resolve(text, &directory(false));
        assert_eq!(refused.content, text);
        assert!(!refused.everyone);
        assert!(!refused.here);
        let granted = resolve(text, &directory(true));
        assert_eq!(granted.content, text);
        assert!(granted.everyone);
        assert!(granted.here);
        assert!(granted.role_ids.is_empty());
        let glued = resolve("@everyoneelse @hereafter @here!", &directory(true));
        assert!(!glued.everyone);
        assert!(glued.here);
        assert_eq!(glued.content, "@everyoneelse @hereafter @here!");
    }

    #[test]
    fn code_escapes_and_addresses_are_not_mentions() {
        let text = "`@bob` ```\n@alice\n``` bob@alice.fr \\@bob mail:@bob x_@bob";
        let resolved = resolve(text, &directory(true));
        assert_eq!(
            resolved.content,
            "`@bob` ```\n@alice\n``` bob@alice.fr \\@bob mail:<@11> x_@bob"
        );
        assert_eq!(resolved.user_ids, [BOB]);
        let unclosed = resolve("``` @bob et `@alice", &directory(false));
        assert_eq!(unclosed.content, "``` @bob et `<@10>");
        let lonely = resolve("``` @bob et @alice", &directory(false));
        assert_eq!(lonely.content, "``` <@11> et <@10>");
        let inline = resolve("avant `code @bob` après @bob", &directory(false));
        assert_eq!(inline.content, "avant `code @bob` après <@11>");
        let unknown = resolve("@personne @ @@bob", &directory(false));
        assert_eq!(unknown.content, "@personne @ @<@11>");
    }

    #[test]
    fn a_token_pasted_as_plain_text_pings_nobody() {
        let text = "<\\@10> <\\@&20> <\\@&1> <\\@everyone> \\@here \\\\<\\@11>";
        let resolved = resolve(text, &directory(true));
        assert_eq!(resolved.content, text);
        assert!(resolved.user_ids.is_empty());
        assert!(resolved.role_ids.is_empty());
        assert!(!resolved.everyone);
        assert!(!resolved.here);
        assert_eq!(candidates(text), Candidates::default());
    }

    #[test]
    fn candidates_list_every_name_variant_and_explicit_identifier() {
        let found = candidates("@Jean-Luc.P. <@10> <@&20> `@code` bob@alice.fr @bob @bob");
        assert!(found.possible);
        assert_eq!(found.names, ["jean-luc.p.", "jean-luc.p", "bob"]);
        assert_eq!(found.user_ids, [ALICE]);
        assert_eq!(candidates("rien à signaler"), Candidates::default());
        let escaped = candidates("\\@bob et bob@example.org");
        assert!(!escaped.possible);
        assert!(escaped.names.is_empty());
        let many: String = (0..300).map(|index| format!("@user{index} ")).collect();
        assert_eq!(candidates(&many).names.len(), MAX_CANDIDATES);
    }

    #[test]
    fn roles_closed_to_mentions_only_answer_to_members_who_may_mention_everyone() {
        let members = [User::named(ALICE, "Alice")];
        let roles = [
            Role {
                mentionable: false,
                ..role(MODERATORS, "Modérateurs")
            },
            role(CHEFS, "Chefs"),
            Role::everyone(GUILD),
        ];
        let content = format!("@Modérateurs @Chefs <@&{MODERATORS}> <@&{CHEFS}>");
        let member = resolve(&content, &Directory::new(&members, &roles, false));
        assert_eq!(member.role_ids, [CHEFS]);
        assert_eq!(
            member.content,
            format!("@Modérateurs <@&{CHEFS}> <@&{MODERATORS}> <@&{CHEFS}>")
        );
        let trusted = resolve(&content, &Directory::new(&members, &roles, true));
        assert_eq!(trusted.role_ids, [MODERATORS, CHEFS]);
        assert_eq!(
            trusted.content,
            format!("<@&{MODERATORS}> <@&{CHEFS}> <@&{MODERATORS}> <@&{CHEFS}>")
        );
    }

    #[test]
    fn direct_messages_only_mention_their_recipients() {
        let channel = DmChannel {
            id: rcord_proto::ids::ChannelId::from_u64(5),
            is_group: true,
            name: None,
            recipients: vec![User::named(ALICE, "Alice"), User::named(BOB, "bob")],
            owner_id: Some(ALICE),
            icon_url: None,
            saved_notes: false,
            is_encrypted: false,
            is_system_dm: false,
            call_encrypted: false,
        };
        let found = in_dm(
            &channel,
            "@alice @jean-luc.p @everyone <@11> <@12>",
            Naming::Names,
        );
        assert_eq!(found.content, "<@10> @jean-luc.p @everyone <@11> <@12>");
        assert_eq!(
            found.users.iter().map(|user| user.id).collect::<Vec<_>>(),
            [ALICE, BOB]
        );
        assert!(found.role_ids.is_empty());
        assert!(found.everyone);
        assert!(found.mention_everyone());
        let untold = in_dm(
            &channel,
            "@alice @everyone <@11> <@12>",
            Naming::Identifiers,
        );
        assert_eq!(untold.content, "@alice @everyone <@11> <@12>");
        assert_eq!(untold.counted(Naming::Identifiers), 3);
        assert_eq!(untold.counted(Naming::Names), 2);
        assert_eq!(found.counted(Naming::Names), 3);
        assert_eq!(untold.users[0].id, BOB);
        assert_eq!((untold.users.len(), untold.everyone), (1, true));
        let plain = in_dm(&channel, "bonjour", Naming::Names);
        assert_eq!(plain, Mentions::plain("bonjour"));
        assert!(!plain.mention_everyone());
    }

    fn table() -> serde_json::Value {
        serde_json::from_str(include_str!(
            "../../../../docs/protocol/mentions-cases.json"
        ))
        .expect("the shared mention table is valid JSON")
    }

    fn snowflake(value: &serde_json::Value) -> rcord_proto::Snowflake {
        value
            .as_str()
            .and_then(rcord_proto::Snowflake::parse_decimal)
            .expect("identifiers of the table are decimal strings")
    }

    fn listed(value: &serde_json::Value) -> Vec<rcord_proto::Snowflake> {
        value
            .as_array()
            .expect("a list of identifiers")
            .iter()
            .map(snowflake)
            .collect()
    }

    fn shared_people(table: &serde_json::Value) -> (Vec<User>, Vec<Role>) {
        let shared = &table["directory"];
        let members: Vec<User> = shared["users"]
            .as_array()
            .expect("users")
            .iter()
            .map(|user| {
                User::named(
                    snowflake(&user["id"]),
                    user["username"].as_str().expect("username"),
                )
            })
            .collect();
        let mut roles: Vec<Role> = shared["roles"]
            .as_array()
            .expect("roles")
            .iter()
            .map(|entry| Role {
                mentionable: entry["mentionable"].as_bool().expect("mentionable"),
                ..role(
                    snowflake(&entry["id"]),
                    entry["name"].as_str().expect("name"),
                )
            })
            .collect();
        assert_eq!(snowflake(&shared["everyone_role"]), GUILD);
        roles.push(Role::everyone(GUILD));
        (members, roles)
    }

    fn assert_resolves_like(resolved: &Resolved, case: &serde_json::Value, label: &str) {
        assert_eq!(resolved.user_ids, listed(&case["users"]), "{label}");
        assert_eq!(resolved.role_ids, listed(&case["roles"]), "{label}");
        assert_eq!(
            resolved.everyone,
            case["everyone"].as_bool().expect("everyone"),
            "{label}"
        );
        assert_eq!(
            resolved.here,
            case["here"].as_bool().expect("here"),
            "{label}"
        );
    }

    #[test]
    fn the_shared_case_table_resolves_typed_and_composed_text_alike() {
        let table = table();
        let (members, roles) = shared_people(&table);
        let cases = table["cases"].as_array().expect("cases");
        assert!(cases.len() >= 30);
        for case in cases {
            let name = case["name"].as_str().expect("name");
            let directory = Directory::new(
                &members,
                &roles,
                case["allowed"].as_bool().expect("allowed"),
            );
            for field in ["typed", "composer"] {
                let resolved = resolve(case[field].as_str().expect("text"), &directory);
                assert_eq!(
                    resolved.content,
                    case["stored"].as_str().expect("stored"),
                    "{name} ({field})"
                );
                assert_resolves_like(&resolved, case, &format!("{name} ({field})"));
            }
        }
    }

    #[test]
    fn the_shared_case_table_holds_what_paste_me_and_spoiler_send() {
        let table = table();
        let (members, roles) = shared_people(&table);
        for case in table["cases"].as_array().expect("cases") {
            let name = case["name"].as_str().expect("name");
            let directory = Directory::new(
                &members,
                &roles,
                case["allowed"].as_bool().expect("allowed"),
            );
            let pasted = case["pasted"].as_str().expect("pasted");
            let resolved = resolve(pasted, &directory);
            assert_eq!(resolved.content, pasted, "{name} (pasted)");
            assert!(resolved.user_ids.is_empty(), "{name} (pasted)");
            assert!(resolved.role_ids.is_empty(), "{name} (pasted)");
            assert!(!resolved.everyone && !resolved.here, "{name} (pasted)");
            assert!(
                mention_scan::live_spots(pasted).is_empty(),
                "{name} (pasted)"
            );
            for field in ["me", "me_composer", "spoiler", "spoiler_composer"] {
                let resolved = resolve(case[field].as_str().expect("text"), &directory);
                assert_resolves_like(&resolved, case, &format!("{name} ({field})"));
            }
        }
    }

    #[test]
    fn a_name_ending_in_backslashes_never_changes_the_mentions_of_an_automation_template() {
        let table = table();
        let (members, roles) = shared_people(&table);
        for case in table["cases"].as_array().expect("cases") {
            let name = case["name"].as_str().expect("name");
            let directory = Directory::new(
                &members,
                &roles,
                case["allowed"].as_bool().expect("allowed"),
            );
            let template = format!("{{username}}{}", case["typed"].as_str().expect("typed"));
            let shown = |username: String| {
                let variables = rcord_proto::automation::Variables {
                    user_id: ALICE,
                    username,
                    server: "Atelier".into(),
                    member_count: 3,
                };
                resolve(
                    &rcord_proto::automation::render(&template, &variables, usize::MAX),
                    &directory,
                )
            };
            let plain = shown("Zoé".into());
            for slashes in 1..=5 {
                let named = shown(format!("Zoé{}", "\\".repeat(slashes)));
                assert_eq!(named.user_ids, plain.user_ids, "{name} ({slashes})");
                assert_eq!(named.role_ids, plain.role_ids, "{name} ({slashes})");
                assert_eq!(named.everyone, plain.everyone, "{name} ({slashes})");
                assert_eq!(named.here, plain.here, "{name} ({slashes})");
            }
        }
    }

    #[test]
    fn the_shared_case_table_lists_the_live_mentions_bots_count() {
        let table = table();
        for case in table["cases"].as_array().expect("cases") {
            let name = case["name"].as_str().expect("name");
            let live: Vec<String> =
                mention_scan::live_spots(case["stored"].as_str().expect("stored"))
                    .into_iter()
                    .filter(|spot| !matches!(spot.kind, SpotKind::At | SpotKind::Channel))
                    .map(|spot| case["stored"].as_str().expect("stored")[spot.bytes].to_string())
                    .fold(Vec::new(), |mut kept, text| {
                        if !kept.contains(&text) {
                            kept.push(text);
                        }
                        kept
                    });
            let expected: Vec<String> = case["live"]
                .as_array()
                .expect("live")
                .iter()
                .map(|entry| entry.as_str().expect("live entry").to_string())
                .collect();
            assert_eq!(live, expected, "{name} (live)");
        }
    }

    #[test]
    fn escaped_tokens_and_broadcasts_notify_nobody() {
        let text = "\\<@10> \\<@&20> \\@everyone \\@here \\<@&1>";
        let resolved = resolve(text, &directory(true));
        assert_eq!(resolved.content, text);
        assert!(resolved.user_ids.is_empty());
        assert!(resolved.role_ids.is_empty());
        assert!(!resolved.everyone);
        assert!(!resolved.here);
        let doubled = resolve("\\\\<@10> \\\\@everyone", &directory(true));
        assert_eq!(doubled.user_ids, [ALICE]);
        assert!(doubled.everyone);
    }

    #[test]
    fn the_scan_stays_linear_on_hostile_text() {
        for unit in [
            "** *** ||*_*",
            "(https://[",
            "[a](https://x",
            "*a ",
            "_a ",
            "`a``",
            "\\*\\_\\",
            "<@1><@&2>@everyone",
            "> @a\n# @b\n",
            "```a",
        ] {
            let small = unit.repeat(16_000 / unit.len());
            let large = unit.repeat(64_000 / unit.len());
            let ratio = mention_scan::steps(&large) as f64 / mention_scan::steps(&small) as f64;
            assert!(
                ratio < 4.5,
                "{unit:?} grew {ratio:.2} times for 4 times more text"
            );
        }
    }
}
