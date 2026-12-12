//! The choice of one reply token, apart from llama.cpp so it can be tested with a fake
//! grammar.

/// What `choose_token` needs from the model output and the grammar of one step.
pub trait TokenChoice {
    type Candidate: Copy;
    type Token: Copy;

    /// The candidate with the highest logit, if the step has any.
    fn likeliest(&self) -> Option<Self::Candidate>;
    fn token_of(&self, candidate: Self::Candidate) -> Self::Token;
    /// Whether the grammar leaves `candidate` unmasked, checked on that one candidate.
    fn grammar_allows(&mut self, candidate: Self::Candidate) -> bool;
    /// The best token of the whole vocabulary after the grammar masked it.
    fn greedy_through_grammar(&mut self) -> Self::Token;
    fn accept(&mut self, token: Self::Token);
}

/// The likeliest token if the grammar allows it, else the best one the grammar leaves in
/// the full vocabulary; the grammar takes the result in exactly once.
pub fn choose_token<C: TokenChoice>(step: &mut C) -> C::Token {
    let allowed = step
        .likeliest()
        .filter(|&candidate| step.grammar_allows(candidate))
        .map(|candidate| step.token_of(candidate));
    let token = match allowed {
        Some(token) => token,
        None => step.greedy_through_grammar(),
    };
    step.accept(token);
    token
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Candidates are `(token, logit)`; the grammar refuses the tokens in `refused`.
    struct FakeStep {
        logits: Vec<(u32, f32)>,
        refused: Vec<u32>,
        checked: Vec<u32>,
        filtered_all: bool,
        accepted: Vec<u32>,
    }

    impl FakeStep {
        fn new(logits: Vec<(u32, f32)>, refused: Vec<u32>) -> Self {
            Self {
                logits,
                refused,
                checked: Vec::new(),
                filtered_all: false,
                accepted: Vec::new(),
            }
        }
    }

    impl TokenChoice for FakeStep {
        type Candidate = (u32, f32);
        type Token = u32;

        fn likeliest(&self) -> Option<(u32, f32)> {
            self.logits
                .iter()
                .copied()
                .reduce(|best, next| if next.1 > best.1 { next } else { best })
        }

        fn token_of(&self, candidate: (u32, f32)) -> u32 {
            candidate.0
        }

        fn grammar_allows(&mut self, candidate: (u32, f32)) -> bool {
            self.checked.push(candidate.0);
            !self.refused.contains(&candidate.0)
        }

        fn greedy_through_grammar(&mut self) -> u32 {
            self.filtered_all = true;
            self.logits
                .iter()
                .filter(|(token, _)| !self.refused.contains(token))
                .copied()
                .reduce(|best, next| if next.1 > best.1 { next } else { best })
                .map(|(token, _)| token)
                .expect("the fake grammar leaves a token")
        }

        fn accept(&mut self, token: u32) {
            self.accepted.push(token);
        }
    }

    #[test]
    fn the_likeliest_token_the_grammar_allows_is_taken_without_filtering_the_vocabulary() {
        let mut step = FakeStep::new(vec![(1, 0.5), (2, 3.0), (3, 1.0)], vec![1]);
        assert_eq!(choose_token(&mut step), 2);
        assert_eq!(step.checked, vec![2]);
        assert!(!step.filtered_all);
        assert_eq!(step.accepted, vec![2]);
    }

    #[test]
    fn a_refused_likeliest_token_falls_back_to_the_best_the_grammar_leaves() {
        let mut step = FakeStep::new(vec![(1, 0.5), (2, 3.0), (3, 1.0)], vec![2]);
        assert_eq!(choose_token(&mut step), 3);
        assert_eq!(step.checked, vec![2]);
        assert!(step.filtered_all);
        assert_eq!(step.accepted, vec![3]);
    }
}
