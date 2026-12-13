use crate::error::AppResult;
use crate::gateway::presence;
use crate::state::AppState;
use rcord_db::repos::{mentions, roles};
use rcord_proto::ids::{RoleId, UserId};
use rcord_proto::rest::{Channel, Role, User};
use rcord_proto::social::DmChannel;
use rcord_proto::Permissions;
use std::collections::{HashMap, HashSet};
use std::ops::Range;

const USERNAME_MAX_CHARS: usize = 32;
const MAX_CANDIDATES: usize = 100;
const EVERYONE_KEYWORD: &str = "everyone";
const HERE_KEYWORD: &str = "here";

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
}

enum Hit {
    Everyone,
    Here,
    Role(RoleId),
    User(UserId),
}

enum Token {
    User(UserId),
    Role(RoleId),
}

impl Directory {
    pub fn new(members: &[User], listed: &[Role], allow_everyone: bool) -> Self {
        let mut roles: Vec<(String, RoleId)> = listed
            .iter()
            .filter(|role| !role.is_everyone())
            .filter(|role| allow_everyone || role.mentionable)
            .map(|role| (role.name.to_lowercase(), role.id))
            .filter(|(name, _)| !name.is_empty())
            .collect();
        roles.sort_by(|left, right| {
            right
                .0
                .chars()
                .count()
                .cmp(&left.0.chars().count())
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
        }
    }

    fn keyword(after: &str, keyword: &str) -> bool {
        after
            .strip_prefix(keyword)
            .is_some_and(|rest| !rest.chars().next().is_some_and(is_word_char))
    }

    fn role_at(&self, after: &str) -> Option<(RoleId, usize)> {
        self.roles.iter().find_map(|(name, id)| {
            let length = name.chars().count();
            let candidate: String = after.chars().take(length).collect();
            let bounded = !after[candidate.len()..]
                .chars()
                .next()
                .is_some_and(|next| is_word_char(next) || next == '~');
            (bounded && candidate.to_lowercase() == *name).then_some((*id, candidate.len()))
        })
    }

    fn user_at(&self, after: &str) -> Option<(UserId, usize)> {
        let mut name = username_run(after);
        loop {
            if let Some(id) = self.users.get(&name.to_lowercase()) {
                return Some((*id, name.len()));
            }
            name = trimmed(name)?;
        }
    }

    fn hit(&self, after: &str) -> Option<(Hit, usize)> {
        if Self::keyword(after, EVERYONE_KEYWORD) {
            return Some((Hit::Everyone, EVERYONE_KEYWORD.len()));
        }
        if Self::keyword(after, HERE_KEYWORD) {
            return Some((Hit::Here, HERE_KEYWORD.len()));
        }
        if let Some((id, length)) = self.role_at(after) {
            return Some((Hit::Role(id), length));
        }
        self.user_at(after)
            .map(|(id, length)| (Hit::User(id), length))
    }
}

fn is_word_char(c: char) -> bool {
    c.is_alphanumeric() || c == '_'
}

fn is_username_char(c: char) -> bool {
    c.is_alphanumeric() || matches!(c, '_' | '-' | '.' | '~')
}

fn username_run(after: &str) -> &str {
    let end = after
        .char_indices()
        .take(USERNAME_MAX_CHARS)
        .take_while(|(_, c)| is_username_char(*c))
        .last()
        .map_or(0, |(index, c)| index + c.len_utf8());
    &after[..end]
}

fn trimmed(name: &str) -> Option<&str> {
    name.strip_suffix(['.', '-', '~'])
        .filter(|shorter| !shorter.is_empty())
}

fn code_ranges(content: &str) -> Vec<Range<usize>> {
    let bytes = content.as_bytes();
    let mut ranges = Vec::new();
    let mut index = 0;
    while index < bytes.len() {
        if bytes[index] != b'`' {
            index += 1;
            continue;
        }
        let fenced = content[index..]
            .strip_prefix("```")
            .and_then(|body| body.find("```"))
            .map(|close| index + close + 6);
        let inline = content[index + 1..]
            .find('`')
            .filter(|close| *close > 0)
            .map(|close| index + close + 2);
        match fenced.or(inline) {
            Some(end) => {
                ranges.push(index..end);
                index = end;
            }
            None => index += 1,
        }
    }
    ranges
}

fn token(rest: &str) -> Option<(Token, usize)> {
    let body = rest.strip_prefix("<@")?;
    let (role, digits_from) = match body.strip_prefix('&') {
        Some(_) => (true, 3),
        None => (false, 2),
    };
    let digits: &str = &rest[digits_from..];
    let length = digits.bytes().take_while(u8::is_ascii_digit).count();
    if !digits[length..].starts_with('>') {
        return None;
    }
    let id = rcord_proto::Snowflake::parse_decimal(&digits[..length])?;
    let consumed = digits_from + length + 1;
    Some(if role {
        (Token::Role(id), consumed)
    } else {
        (Token::User(id), consumed)
    })
}

fn push_unique<T: PartialEq + Copy>(list: &mut Vec<T>, value: T) {
    if !list.contains(&value) && list.len() < MAX_CANDIDATES {
        list.push(value);
    }
}

fn walk(
    content: &str,
    mut on_token: impl FnMut(&str, Option<char>) -> Option<(String, usize)>,
) -> String {
    let code = code_ranges(content);
    let mut out = String::with_capacity(content.len());
    let mut index = 0;
    let mut previous: Option<char> = None;
    while index < content.len() {
        if let Some(range) = code.iter().find(|range| range.start == index) {
            out.push_str(&content[range.clone()]);
            index = range.end;
            previous = Some('`');
            continue;
        }
        let rest = &content[index..];
        let Some(current) = rest.chars().next() else {
            break;
        };
        if matches!(current, '@' | '<') {
            if let Some((replacement, consumed)) = on_token(rest, previous) {
                out.push_str(&replacement);
                index += consumed;
                previous = Some('>');
                continue;
            }
        }
        out.push(current);
        index += current.len_utf8();
        previous = Some(current);
    }
    out
}

fn opens_mention(previous: Option<char>) -> bool {
    previous != Some('\\') && !previous.is_some_and(is_word_char)
}

pub(super) fn candidates(content: &str) -> Candidates {
    let mut found = Candidates::default();
    if !content.contains('@') {
        return found;
    }
    walk(content, |rest, previous| {
        if let Some((parsed, consumed)) = token(rest) {
            found.possible = true;
            if let Token::User(id) = parsed {
                push_unique(&mut found.user_ids, id);
            }
            return Some((rest[..consumed].to_string(), consumed));
        }
        let after = rest.strip_prefix('@').filter(|_| opens_mention(previous))?;
        found.possible = true;
        let mut name = username_run(after);
        while !name.is_empty() && found.names.len() < MAX_CANDIDATES {
            let lowered = name.to_lowercase();
            if !found.names.contains(&lowered) {
                found.names.push(lowered);
            }
            match trimmed(name) {
                Some(shorter) => name = shorter,
                None => break,
            }
        }
        None
    });
    found
}

pub(super) fn resolve(content: &str, directory: &Directory) -> Resolved {
    let mut resolved = Resolved::default();
    let rewritten = walk(content, |rest, previous| {
        if let Some((parsed, consumed)) = token(rest) {
            match parsed {
                Token::User(id) if directory.user_ids.contains(&id) => {
                    push_unique(&mut resolved.user_ids, id);
                }
                Token::Role(id) if directory.everyone_role == Some(id) => {
                    resolved.everyone = resolved.everyone || directory.allow_everyone;
                }
                Token::Role(id) if directory.role_ids.contains(&id) => {
                    push_unique(&mut resolved.role_ids, id);
                }
                _ => {}
            }
            return Some((rest[..consumed].to_string(), consumed));
        }
        let after = rest.strip_prefix('@').filter(|_| opens_mention(previous))?;
        let (hit, length) = directory.hit(after)?;
        let consumed = 1 + length;
        let replacement = match hit {
            Hit::Everyone => {
                resolved.everyone = resolved.everyone || directory.allow_everyone;
                rest[..consumed].to_string()
            }
            Hit::Here => {
                resolved.here = resolved.here || directory.allow_everyone;
                rest[..consumed].to_string()
            }
            Hit::Role(id) => {
                push_unique(&mut resolved.role_ids, id);
                format!("<@&{id}>")
            }
            Hit::User(id) => {
                push_unique(&mut resolved.user_ids, id);
                format!("<@{id}>")
            }
        };
        Some((replacement, consumed))
    });
    resolved.content = rewritten;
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
) -> AppResult<Mentions> {
    let found = candidates(content);
    if !found.possible {
        return Ok(Mentions::plain(content));
    }
    let pool = &state.db.pool;
    let mut known = mentions::members_named(pool, channel.guild_id, &found.names).await?;
    for member in mentions::members_among(pool, channel.guild_id, &found.user_ids).await? {
        if !known.iter().any(|existing| existing.id == member.id) {
            known.push(member);
        }
    }
    let listed = roles::list(pool, channel.guild_id).await?;
    let allow_everyone = granted.contains(Permissions::MENTION_EVERYONE);
    let directory = Directory::new(&known, &listed, allow_everyone);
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

pub(super) fn in_dm(channel: &DmChannel, content: &str) -> Mentions {
    if !candidates(content).possible {
        return Mentions::plain(content);
    }
    let directory = Directory::new(&channel.recipients, &[], true);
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
        };
        let found = in_dm(&channel, "@alice @jean-luc.p @everyone <@11> <@12>");
        assert_eq!(found.content, "<@10> @jean-luc.p @everyone <@11> <@12>");
        assert_eq!(
            found.users.iter().map(|user| user.id).collect::<Vec<_>>(),
            [ALICE, BOB]
        );
        assert!(found.role_ids.is_empty());
        assert!(found.everyone);
        assert!(found.mention_everyone());
        let plain = in_dm(&channel, "bonjour");
        assert_eq!(plain, Mentions::plain("bonjour"));
        assert!(!plain.mention_everyone());
    }
}
