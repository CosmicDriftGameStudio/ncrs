#![allow(
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::panic,
    clippy::tests_outside_test_module,
    clippy::indexing_slicing,
    reason = "test code: a failing assertion is the signal; an integration test file: the tests are the file"
)]

use ncrs_mail::{challenge_for, random_state, MailError, Pkce, RandomSource};

/// Hands out the same bytes again and again, so a "random" value is known.
struct FixedBytes {
    seed: Vec<u8>,
    at: usize,
}

impl FixedBytes {
    fn new(seed: &[u8]) -> Self {
        Self {
            seed: seed.to_vec(),
            at: 0,
        }
    }
}

impl RandomSource for FixedBytes {
    fn fill(&mut self, dest: &mut [u8]) -> Result<(), MailError> {
        for byte in dest {
            *byte = self.seed[self.at % self.seed.len()];
            self.at += 1;
        }
        Ok(())
    }
}

/// The octets of the verifier in RFC 7636, appendix B.
const RFC_OCTETS: [u8; 32] = [
    116, 24, 223, 180, 151, 153, 224, 37, 79, 250, 96, 125, 216, 173, 187, 186, 22, 212, 37, 77,
    105, 214, 191, 240, 91, 88, 5, 88, 83, 132, 141, 121,
];
const RFC_VERIFIER: &str = "dBjftJeZ4CVP-mB92K27uhbUJU1p1r_wW1gFWFOEjXk";
const RFC_CHALLENGE: &str = "E9Melhoa2OwvFrEMTJguCHaoeK1t8URWbuGJSstw-cM";

#[test]
fn the_rfc_example_gives_the_known_verifier_and_challenge() {
    let pkce = Pkce::generate(&mut FixedBytes::new(&RFC_OCTETS)).unwrap();
    assert_eq!(pkce.verifier.as_str(), RFC_VERIFIER);
    assert_eq!(pkce.challenge, RFC_CHALLENGE);
}

#[test]
fn the_challenge_of_a_verifier_is_its_s256_hash() {
    assert_eq!(challenge_for(RFC_VERIFIER), RFC_CHALLENGE);
}

#[test]
fn the_state_has_its_own_length_and_uses_the_url_safe_alphabet() {
    let state = random_state(&mut FixedBytes::new(&[0xfb, 0xff])).unwrap();
    assert_eq!(state.len(), 22);
    assert!(state
        .chars()
        .all(|c| c.is_ascii_alphanumeric() || c == '-' || c == '_'));
}

#[test]
fn a_verifier_is_long_enough_for_the_rfc() {
    let pkce = Pkce::generate(&mut FixedBytes::new(&[7])).unwrap();
    assert!((43..=128).contains(&pkce.verifier.len()));
}

#[test]
fn a_failing_random_source_is_an_error() {
    struct Broken;
    impl RandomSource for Broken {
        fn fill(&mut self, _dest: &mut [u8]) -> Result<(), MailError> {
            Err(MailError::Protocol("no random".to_owned()))
        }
    }
    Pkce::generate(&mut Broken).unwrap_err();
}
