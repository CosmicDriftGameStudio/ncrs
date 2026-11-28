use base64::engine::general_purpose::URL_SAFE_NO_PAD;
use base64::Engine as _;
use sha2::{Digest as _, Sha256};
use zeroize::Zeroizing;

use crate::error::MailError;
use crate::random::RandomSource;

const VERIFIER_BYTES: usize = 32;
const STATE_BYTES: usize = 16;

/// A PKCE verifier and the S256 challenge of it (RFC 7636).
pub struct Pkce {
    pub verifier: Zeroizing<String>,
    pub challenge: String,
}

impl std::fmt::Debug for Pkce {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Pkce").finish_non_exhaustive()
    }
}

impl Pkce {
    pub fn generate(random: &mut dyn RandomSource) -> Result<Self, MailError> {
        let verifier = random_text(random, VERIFIER_BYTES)?;
        let challenge = challenge_for(&verifier);
        Ok(Self {
            verifier: Zeroizing::new(verifier),
            challenge,
        })
    }
}

pub fn challenge_for(verifier: &str) -> String {
    let digest = Sha256::digest(verifier.as_bytes());
    URL_SAFE_NO_PAD.encode(digest.as_slice())
}

/// A fresh value for the `state` parameter.
pub fn random_state(random: &mut dyn RandomSource) -> Result<String, MailError> {
    random_text(random, STATE_BYTES)
}

fn random_text(random: &mut dyn RandomSource, length: usize) -> Result<String, MailError> {
    let mut bytes = Zeroizing::new(vec![0; length]);
    random.fill(bytes.as_mut_slice())?;
    Ok(URL_SAFE_NO_PAD.encode(bytes.as_slice()))
}
