use super::channels::visible_to;
use crate::error::AppResult;
use crate::state::AppState;
use rcord_db::repos::channels;
use rcord_proto::automation::{Automation, AutomationAction, AutomationTrigger};
use rcord_proto::automod::{AutomodAction, AutomodRule};
use rcord_proto::feed::ChannelFeed;
use rcord_proto::ids::{ChannelId, GuildId, MessageId, UserId, UNSEEN_CHANNEL};
use std::collections::HashSet;

pub(super) struct Unseen(HashSet<ChannelId>);

impl Unseen {
    pub(super) async fn by(
        state: &AppState,
        guild_id: GuildId,
        user_id: UserId,
    ) -> AppResult<Self> {
        let rooms = channels::list_guild(&state.db.pool, guild_id).await?;
        let mut unseen: HashSet<ChannelId> = rooms.iter().map(|room| room.id).collect();
        for room in visible_to(state, guild_id, user_id, rooms).await? {
            unseen.remove(&room.id);
        }
        Ok(Self(unseen))
    }

    pub(super) fn hides(&self, channel_id: ChannelId) -> bool {
        self.0.contains(&channel_id)
    }

    fn told(&self, channel_id: ChannelId) -> ChannelId {
        if self.hides(channel_id) {
            UNSEEN_CHANNEL
        } else {
            channel_id
        }
    }

    pub(super) fn feed(&self, feed: ChannelFeed) -> ChannelFeed {
        ChannelFeed {
            channel_id: self.told(feed.channel_id),
            ..feed
        }
    }

    pub(super) fn rule(&self, mut rule: AutomodRule) -> AutomodRule {
        for action in &mut rule.actions {
            if let AutomodAction::SendAlert { channel_id } = action {
                *channel_id = self.told(*channel_id);
            }
        }
        let named = rule.exempt_channel_ids.len();
        rule.exempt_channel_ids
            .retain(|channel_id| !self.hides(*channel_id));
        if rule.exempt_channel_ids.len() < named {
            rule.exempt_channel_ids.push(UNSEEN_CHANNEL);
        }
        rule
    }

    pub(super) fn automation(&self, mut automation: Automation) -> Automation {
        match &mut automation.trigger {
            AutomationTrigger::KeywordMatch {
                channel_id: Some(channel_id),
                ..
            } => *channel_id = self.told(*channel_id),
            AutomationTrigger::ReactionAdd {
                channel_id,
                message_id,
                ..
            } if self.hides(*channel_id) => {
                *channel_id = UNSEEN_CHANNEL;
                *message_id = MessageId::default();
            }
            _ => {}
        }
        for action in &mut automation.actions {
            if let AutomationAction::SendMessage {
                channel_id: Some(channel_id),
                ..
            }
            | AutomationAction::SendEmbed {
                channel_id: Some(channel_id),
                ..
            } = action
            {
                *channel_id = self.told(*channel_id);
            }
        }
        automation
    }
}
