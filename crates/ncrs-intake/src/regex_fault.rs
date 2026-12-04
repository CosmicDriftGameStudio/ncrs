//! Where and why a regular expression does not compile, for the few causes a
//! form can name in plain words.

use ncrs_index::compile_bounded_regex;

/// The causes with a sentence of their own; everything else is [`RegexCause::Other`].
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum RegexCause {
    UnclosedGroup,
    UnopenedGroup,
    UnclosedClass,
    NothingToRepeat,
    Other,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct RegexFault {
    pub cause: RegexCause,
    /// Characters before the place the engine points at, in the value as typed.
    pub column: usize,
}

/// The engine prints the pattern and a line of `^` under the place, both
/// indented by four spaces.
const ENGINE_INDENT: usize = 4;

fn cause_of(reason: &str) -> RegexCause {
    match reason {
        "unclosed group" => RegexCause::UnclosedGroup,
        "unopened group" => RegexCause::UnopenedGroup,
        "unclosed character class" => RegexCause::UnclosedClass,
        "repetition operator missing expression" => RegexCause::NothingToRepeat,
        _ => RegexCause::Other,
    }
}

/// `None` when the value compiles (or is blank).
pub fn regex_fault(value: &str) -> Option<RegexFault> {
    let trimmed = value.trim();
    let message = compile_bounded_regex(trimmed).err()?.to_string();
    let lead = value.chars().count() - value.trim_start().chars().count();
    let reason = message
        .lines()
        .rfind(|line| !line.trim().is_empty())
        .unwrap_or_default()
        .trim()
        .trim_start_matches("error:")
        .trim();
    let marker = message
        .lines()
        .find(|line| line.trim_start().starts_with('^'))
        .and_then(|line| line.find('^'))
        .map_or(0, |at| at.saturating_sub(ENGINE_INDENT));
    Some(RegexFault {
        cause: cause_of(reason),
        column: lead + marker,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn an_unclosed_group_points_at_its_bracket() {
        assert_eq!(
            regex_fault(r"(RE-\d+"),
            Some(RegexFault {
                cause: RegexCause::UnclosedGroup,
                column: 0
            })
        );
        assert_eq!(
            regex_fault(r"  RE-(\d+"),
            Some(RegexFault {
                cause: RegexCause::UnclosedGroup,
                column: 5
            })
        );
    }

    #[test]
    fn the_other_known_causes_are_told_apart() {
        let cause = |value| regex_fault(value).map(|fault| fault.cause);
        assert_eq!(cause("a)"), Some(RegexCause::UnopenedGroup));
        assert_eq!(cause("[abc"), Some(RegexCause::UnclosedClass));
        assert_eq!(cause("*a"), Some(RegexCause::NothingToRepeat));
        assert_eq!(cause(r"\d+"), None);
    }
}
