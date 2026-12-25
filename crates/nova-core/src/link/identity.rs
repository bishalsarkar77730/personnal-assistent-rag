use std::sync::Arc;

use anyhow::{Context, Result, anyhow};
use aws_lc_rs::rand::{SecureRandom, SystemRandom};
use base64::Engine;
use base64::engine::general_purpose::STANDARD;
use parking_lot::Mutex;
use rcgen::{CertificateParams, DnType, KeyPair};
use rustls::ServerConfig;
use rustls::pki_types::{CertificateDer, PrivateKeyDer, PrivatePkcs8KeyDer};

use super::wire::sha256;
use crate::vault::{self, PHONE_LINK};

#[derive(Clone)]
pub enum Keys {
    Vault,
    Memory(Arc<Mutex<Option<String>>>),
}

pub struct Identity {
    pub tls: Arc<ServerConfig>,
    pub fingerprint: [u8; 32],
}

impl Keys {
    fn load(&self) -> Result<Option<String>> {
        match self {
            Self::Memory(kept) => Ok(kept.lock().clone()),
            Self::Vault => vault::load(PHONE_LINK),
        }
    }

    fn store(&self, text: &str) -> Result<()> {
        match self {
            Self::Memory(kept) => {
                *kept.lock() = Some(text.to_owned());
                Ok(())
            }
            Self::Vault => vault::store(PHONE_LINK, text).context("cannot store the phone link key"),
        }
    }
}

impl Identity {
    pub fn open(keys: &Keys) -> Result<Self> {
        if let Some(text) = keys.load()? {
            match Self::from_text(&text) {
                Ok(identity) => return Ok(identity),
                Err(_) => tracing::warn!("the phone link key is damaged, making a new one"),
            }
        }
        let text = create()?;
        let identity = Self::from_text(&text)?;
        keys.store(&text)?;
        Ok(identity)
    }

    fn from_text(text: &str) -> Result<Self> {
        let (key, certificate) = text.split_once('.').context("not a phone link key")?;
        let key = PrivateKeyDer::Pkcs8(PrivatePkcs8KeyDer::from(STANDARD.decode(key)?));
        let certificate = STANDARD.decode(certificate)?;
        let fingerprint = sha256(&[&certificate]);
        let tls = ServerConfig::builder_with_provider(Arc::new(rustls::crypto::aws_lc_rs::default_provider()))
            .with_safe_default_protocol_versions()?
            .with_no_client_auth()
            .with_single_cert(vec![CertificateDer::from(certificate)], key)?;
        Ok(Self { tls: Arc::new(tls), fingerprint })
    }
}

fn create() -> Result<String> {
    let key = KeyPair::generate()?;
    let mut params = CertificateParams::new(vec!["nova.local".to_owned()])?;
    params.distinguished_name.push(DnType::CommonName, "Nova");
    let certificate = params.self_signed(&key)?;
    Ok(format!("{}.{}", STANDARD.encode(key.serialize_der()), STANDARD.encode(certificate.der())))
}

pub fn random<const N: usize>() -> Result<[u8; N]> {
    let mut bytes = [0; N];
    SystemRandom::new().fill(&mut bytes).map_err(|_| anyhow!("Windows gave no random numbers"))?;
    Ok(bytes)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn an_identity_is_kept_and_a_damaged_one_is_replaced() {
        let kept = Arc::new(Mutex::new(None));
        let keys = Keys::Memory(kept.clone());
        let first = Identity::open(&keys).unwrap().fingerprint;
        assert_eq!(Identity::open(&keys).unwrap().fingerprint, first);
        let text = kept.lock().clone().unwrap();
        let other = create().unwrap();
        let mixed = format!("{}.{}", text.split_once('.').unwrap().0, other.split_once('.').unwrap().1);
        for damaged in ["", "x.y", &text[..text.len() / 2], &mixed] {
            *kept.lock() = Some(damaged.to_owned());
            let next = Identity::open(&keys).unwrap().fingerprint;
            assert_ne!(next, first);
            assert_eq!(Identity::open(&keys).unwrap().fingerprint, next);
        }
    }
}
