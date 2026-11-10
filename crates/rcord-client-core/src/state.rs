use rcord_proto::rest::{Channel, Guild, Message, User};
use std::collections::HashMap;

#[derive(Default)]
pub struct ClientState {
    pub user: Option<User>,
    pub guilds: Vec<Guild>,
    pub channels: HashMap<u64, Vec<Channel>>,
    pub messages: HashMap<u64, Vec<Message>>,
}
