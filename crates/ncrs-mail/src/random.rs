use crate::error::MailError;

/// Where the PKCE verifier and the state come from; tests hand in fixed bytes.
pub trait RandomSource {
    fn fill(&mut self, dest: &mut [u8]) -> Result<(), MailError>;
}

/// The operating system's random numbers.
#[derive(Debug, Default, Clone, Copy)]
pub struct SystemRandom;

impl RandomSource for SystemRandom {
    fn fill(&mut self, dest: &mut [u8]) -> Result<(), MailError> {
        getrandom::fill(dest).map_err(|_unavailable| {
            MailError::Protocol("the system has no random numbers".to_owned())
        })
    }
}
