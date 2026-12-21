use openmls::prelude::{
    BasicCredential, CredentialWithKey, KeyPackage, KeyPackageBuilder, MlsMessageOut,
};
use openmls_basic_credential::SignatureKeyPair;
use openmls_rust_crypto::OpenMlsRustCrypto;
use openmls_traits::signatures::Signer as _;
use openmls_traits::OpenMlsProvider as _;

pub use openmls;
pub use openmls_traits;

use crate::{identity_of, key_package, serialize, CIPHERSUITE};

pub struct Forger {
    pub user: u64,
    pub provider: OpenMlsRustCrypto,
    pub signer: SignatureKeyPair,
}

impl Forger {
    pub fn new(user: u64) -> Self {
        let provider = OpenMlsRustCrypto::default();
        let signer = SignatureKeyPair::new(CIPHERSUITE.signature_algorithm()).expect("signer");
        signer.store(provider.storage()).expect("stored signer");
        Self {
            user,
            provider,
            signer,
        }
    }

    pub fn credential(&self) -> CredentialWithKey {
        CredentialWithKey {
            credential: BasicCredential::new(identity_of(self.user).to_vec()).into(),
            signature_key: self.signer.public().into(),
        }
    }

    pub fn package(&self, shape: impl FnOnce(KeyPackageBuilder) -> KeyPackageBuilder) -> Vec<u8> {
        let bundle = shape(KeyPackage::builder())
            .build(CIPHERSUITE, &self.provider, &self.signer, self.credential())
            .expect("forged key package");
        serialize(&MlsMessageOut::from(bundle.key_package().clone())).expect("key package bytes")
    }

    pub fn sign(&self, label: &str, content: &[u8]) -> Vec<u8> {
        let label = format!("MLS 1.0 {label}");
        let mut payload = varint(label.len());
        payload.extend_from_slice(label.as_bytes());
        payload.extend(varint(content.len()));
        payload.extend_from_slice(content);
        self.signer.sign(&payload).expect("signature")
    }

    pub fn with_keys(&self, init: Option<&[u8]>, encryption: Option<&[u8]>) -> Vec<u8> {
        let bytes = self.package(|builder| builder);
        let leaf_len = key_package(&self.provider, &bytes)
            .and_then(|package| serialize(package.leaf_node()))
            .expect("leaf bytes")
            .len();
        let leaf_at = 41;
        let signed = |end: usize| {
            assert_eq!(
                &bytes[end - 66..end - 64],
                &[0x40, 0x40],
                "signature length"
            );
            end - 66
        };
        assert_eq!(bytes[8], 0x20, "init key length");
        let mut content = bytes[leaf_at..signed(leaf_at + leaf_len)].to_vec();
        assert_eq!(content[0], 0x20, "encryption key length");
        if let Some(key) = encryption {
            content[1..33].copy_from_slice(key);
        }
        let mut leaf = content.clone();
        leaf.extend([0x40, 0x40]);
        leaf.extend(self.sign("LeafNodeTBS", &content));
        let mut tbs = bytes[4..9].to_vec();
        match init {
            Some(key) => tbs.extend_from_slice(key),
            None => tbs.extend_from_slice(&bytes[9..41]),
        }
        tbs.extend(leaf);
        tbs.extend_from_slice(&bytes[leaf_at + leaf_len..signed(bytes.len())]);
        let mut forged = bytes[..4].to_vec();
        forged.extend_from_slice(&tbs);
        forged.extend([0x40, 0x40]);
        forged.extend(self.sign("KeyPackageTBS", &tbs));
        assert!(
            key_package(&self.provider, &forged).is_some(),
            "the forged package still carries valid signatures"
        );
        forged
    }
}

pub fn varint(length: usize) -> Vec<u8> {
    if length < 0x40 {
        vec![length as u8]
    } else {
        vec![0x40 | (length >> 8) as u8, (length & 0xff) as u8]
    }
}

pub fn init_key_of(package: &[u8]) -> Vec<u8> {
    assert_eq!(package[8], 0x20);
    package[9..41].to_vec()
}

pub fn low_order_point() -> [u8; 32] {
    let mut point = [0u8; 32];
    point[0] = 1;
    point
}
