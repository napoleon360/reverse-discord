#[cfg(test)]
mod tests;

use base64::engine::general_purpose::STANDARD;
use base64::Engine as _;
use rcord_mls::{Applied, Fault, Session, Status};
use wasm_bindgen::prelude::wasm_bindgen;

#[wasm_bindgen]
pub struct Reply {
    verdict: &'static str,
    group_info: Option<String>,
    ratchet_tree: Option<String>,
    commit: Option<String>,
    welcome: Option<String>,
}

#[wasm_bindgen]
impl Reply {
    #[wasm_bindgen(getter)]
    pub fn verdict(&self) -> String {
        self.verdict.to_owned()
    }

    #[wasm_bindgen(getter)]
    pub fn group_info(&self) -> Option<String> {
        self.group_info.clone()
    }

    #[wasm_bindgen(getter)]
    pub fn ratchet_tree(&self) -> Option<String> {
        self.ratchet_tree.clone()
    }

    #[wasm_bindgen(getter)]
    pub fn commit(&self) -> Option<String> {
        self.commit.clone()
    }

    #[wasm_bindgen(getter)]
    pub fn welcome(&self) -> Option<String> {
        self.welcome.clone()
    }
}

impl Reply {
    fn with_verdict(verdict: &'static str) -> Self {
        Self {
            verdict,
            group_info: None,
            ratchet_tree: None,
            commit: None,
            welcome: None,
        }
    }

    fn from_fault(fault: Fault) -> Self {
        Self::with_verdict(match fault {
            Fault::Ignored => "ignored",
            Fault::Corrupt => "corrupt",
            Fault::Resync | Fault::Library => "resync",
        })
    }

    fn settled(result: Result<(), Fault>) -> Self {
        match result {
            Ok(()) => Self::with_verdict("ok"),
            Err(fault) => Self::from_fault(fault),
        }
    }
}

#[wasm_bindgen]
pub struct Senders {
    epoch: u64,
    own: u32,
    leaves: Vec<u32>,
    users: Vec<String>,
    keys: Vec<u8>,
    signers: Vec<u8>,
    authenticator: Vec<u8>,
}

#[wasm_bindgen]
impl Senders {
    #[wasm_bindgen(getter)]
    pub fn epoch(&self) -> u64 {
        self.epoch
    }

    #[wasm_bindgen(getter)]
    pub fn own(&self) -> u32 {
        self.own
    }

    #[wasm_bindgen(getter)]
    pub fn leaves(&self) -> Vec<u32> {
        self.leaves.clone()
    }

    #[wasm_bindgen(getter)]
    pub fn users(&self) -> Vec<String> {
        self.users.clone()
    }

    #[wasm_bindgen(getter)]
    pub fn signers(&self) -> Vec<u8> {
        self.signers.clone()
    }

    #[wasm_bindgen(getter)]
    pub fn authenticator(&self) -> Vec<u8> {
        self.authenticator.clone()
    }

    pub fn take_keys(&mut self) -> Vec<u8> {
        std::mem::take(&mut self.keys)
    }
}

fn decode(value: &str) -> Result<Vec<u8>, Fault> {
    STANDARD.decode(value).map_err(|_| Fault::Resync)
}

fn encode(bytes: &[u8]) -> String {
    STANDARD.encode(bytes)
}

fn user(value: &str) -> Result<u64, Fault> {
    value.parse::<u64>().map_err(|_| Fault::Resync)
}

#[wasm_bindgen]
pub struct VoiceMls {
    session: Session,
}

#[wasm_bindgen]
impl VoiceMls {
    pub fn open(user_id: &str) -> Option<VoiceMls> {
        let id = user(user_id).ok()?;
        Session::new(id).ok().map(|session| Self { session })
    }

    pub fn key_package(&self) -> String {
        encode(self.session.key_package())
    }

    pub fn signature_key(&self) -> String {
        encode(self.session.signature_key())
    }

    pub fn status(&self) -> String {
        match self.session.status() {
            Status::Waiting => "waiting",
            Status::Joined => "joined",
            Status::Committing => "committing",
        }
        .to_owned()
    }

    pub fn group_id(&self) -> Option<String> {
        self.session.group_id().map(|id| encode(&id))
    }

    pub fn epoch(&self) -> Option<u64> {
        self.session.epoch()
    }

    pub fn authenticator(&self) -> Option<String> {
        self.session.authenticator().map(|bytes| {
            bytes
                .iter()
                .map(|byte| format!("{byte:02x}"))
                .collect::<String>()
        })
    }

    pub fn members(&self) -> Vec<String> {
        self.session
            .members()
            .into_iter()
            .map(|member| member.to_string())
            .collect()
    }

    pub fn senders(&self) -> Option<Senders> {
        let listed = self.session.sender_keys()?;
        let holders = self.session.holders()?;
        Some(Senders {
            epoch: self.session.epoch()?,
            own: self.session.own_leaf()?,
            signers: listed
                .iter()
                .map(|sender| holders.iter().find(|holder| holder.leaf == sender.leaf))
                .collect::<Option<Vec<_>>>()?
                .into_iter()
                .flat_map(|holder| holder.signature_key.clone())
                .collect(),
            authenticator: self.session.authenticator()?,
            leaves: listed.iter().map(|sender| sender.leaf).collect(),
            users: listed
                .iter()
                .map(|sender| sender.user.to_string())
                .collect(),
            keys: listed.into_iter().flat_map(|sender| sender.key).collect(),
        })
    }

    pub fn external_sender(&mut self, signature_key: &str, identity: &str) -> Reply {
        Reply::settled(decode(signature_key).and_then(|key| {
            self.session
                .accept_external_sender(&key, identity.as_bytes())
        }))
    }

    pub fn create(&mut self, group_id: &str) -> Reply {
        match decode(group_id).and_then(|id| self.session.create(&id)) {
            Ok(founded) => Reply {
                group_info: Some(encode(&founded.group_info)),
                ratchet_tree: Some(encode(&founded.ratchet_tree)),
                ..Reply::with_verdict("ok")
            },
            Err(fault) => Reply::from_fault(fault),
        }
    }

    pub fn welcome(
        &mut self,
        group_id: &str,
        epoch: u64,
        welcome: &str,
        confirmation_tag: &str,
    ) -> Reply {
        Reply::settled(decode(group_id).and_then(|id| {
            decode(welcome).and_then(|bytes| {
                decode(confirmation_tag)
                    .and_then(|tag| self.session.welcome(&id, epoch, &bytes, &tag))
            })
        }))
    }

    pub fn admission(&self) -> Option<u64> {
        self.session.admission()
    }

    pub fn proposals(
        &mut self,
        group_id: &str,
        epoch: u64,
        proposals: Vec<String>,
        committer: &str,
        roster: Vec<String>,
    ) -> Reply {
        let parsed = (|| {
            let id = decode(group_id)?;
            let messages = proposals
                .iter()
                .map(|proposal| decode(proposal))
                .collect::<Result<Vec<_>, _>>()?;
            let roster = roster
                .iter()
                .map(|member| user(member))
                .collect::<Result<Vec<_>, _>>()?;
            Ok((id, messages, user(committer)?, roster))
        })();
        let outcome = parsed.and_then(|(id, messages, committer, roster)| {
            self.session
                .proposals(&id, epoch, &messages, committer, &roster)
        });
        match outcome {
            Ok(Some(submitted)) => Reply {
                commit: Some(encode(&submitted.commit)),
                welcome: submitted.welcome.as_deref().map(encode),
                ..Reply::with_verdict("ok")
            },
            Ok(None) => Reply::with_verdict("ok"),
            Err(fault) => Reply::from_fault(fault),
        }
    }

    pub fn commit(&mut self, group_id: &str, epoch: u64, commit: &str) -> Reply {
        let outcome = decode(group_id).and_then(|id| {
            decode(commit).and_then(|bytes| self.session.commit(&id, epoch, &bytes))
        });
        match outcome {
            Ok(Applied::Advanced) => Reply::with_verdict("ok"),
            Ok(Applied::Removed) => Reply::with_verdict("removed"),
            Err(fault) => Reply::from_fault(fault),
        }
    }

    pub fn rejected(&mut self) -> Reply {
        Reply::settled(self.session.rejected())
    }
}
