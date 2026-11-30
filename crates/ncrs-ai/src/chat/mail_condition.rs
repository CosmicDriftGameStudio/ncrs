//! The question that has the model name the word that tells the mails of a
//! sender that belong to a rule from the ones that do not. The word becomes a
//! text condition the user sees and can change; the code checks it against the
//! mails before it is offered.

use jsonc_parser::{parse_to_value, JsonValue, ParseOptions};

use crate::error::AiError;

/// The longest word taken from a reply, in characters.
pub const MAX_CONDITION_WORD_CHARS: usize = 40;
/// How much of a mail the model is shown, in characters.
const MAX_SAMPLE_CHARS: usize = 300;
/// The mails of each side the model is shown.
const MAX_SAMPLES: usize = 8;

pub const MAIL_CONDITION_SYSTEM_PROMPT: &str = "You help to sort e-mail by rules. All mails come from one sender; some of them belong to a rule (\"fitting\"), the others do not (\"others\"). You get the subject and the start of the text of each. Name one word or short phrase that occurs in every fitting mail and in none of the others, in the language of the mails. If there is none, answer with an empty word. Reply with exactly one JSON object {\"word\":\"...\"}.";

/// A mail as the model is shown it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct MailSample {
    pub subject: String,
    pub text: String,
}

/// What the model is told about the mails of one sender.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct MailConditionRequest {
    pub sender: String,
    pub fitting: Vec<MailSample>,
    pub others: Vec<MailSample>,
}

pub fn mail_condition_user_message(request: &MailConditionRequest) -> String {
    let mut message = format!("Sender: {}\n", request.sender);
    for (label, samples) in [("fitting", &request.fitting), ("others", &request.others)] {
        message.push_str(&format!("Mails that are {label}:\n"));
        for sample in samples.iter().take(MAX_SAMPLES) {
            let start: String = sample.text.chars().take(MAX_SAMPLE_CHARS).collect();
            message.push_str(&format!("- Subject: {}\n  Text: {start}\n", sample.subject));
        }
    }
    message
}

/// One JSON object with the word, which may be empty; the model cannot write anything else.
pub fn mail_condition_grammar() -> String {
    r#"root ::= "{" ws "\"word\"" ws ":" ws string ws "}"
string ::= "\"" char* "\""
ws ::= [ \t\n]{0,2}
char ::= [^"\\\x7F\x00-\x1F] | "\\" (["\\/bfnrt] | "u" [0-9a-fA-F]{4})
"#
    .to_owned()
}

/// The word of a reply, or `None` when the model found none; a reply that is
/// no JSON object with a word, or a word that is too long or has control
/// characters, is an error.
pub fn parse_mail_condition(raw: &str) -> Result<Option<String>, AiError> {
    let parsed = parse_to_value(raw, &ParseOptions::default())
        .map_err(|_syntax| AiError::BadReply("not valid JSON"))?;
    let Some(JsonValue::Object(reply)) = parsed else {
        return Err(AiError::BadReply("not a JSON object"));
    };
    let word = reply
        .get_string("word")
        .ok_or(AiError::BadReply("no word"))?
        .trim();
    if word.is_empty() {
        return Ok(None);
    }
    if word.chars().any(char::is_control) {
        return Err(AiError::BadReply("the word has control characters"));
    }
    if word.chars().count() > MAX_CONDITION_WORD_CHARS {
        return Err(AiError::BadReply("the word is too long"));
    }
    Ok(Some(word.to_owned()))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_word_is_taken_and_an_empty_one_means_none() {
        assert_eq!(
            parse_mail_condition(r#"{"word":" Termin "}"#).unwrap(),
            Some("Termin".to_owned())
        );
        assert_eq!(parse_mail_condition(r#"{"word":""}"#).unwrap(), None);
    }

    #[test]
    fn the_grammar_names_the_key_the_parser_reads_and_allows_an_empty_word() {
        let grammar = mail_condition_grammar();
        assert!(grammar.contains(r#"\"word\""#));
        assert!(grammar.contains("char*"));
        assert_eq!(parse_mail_condition(r#"{ "word" : "" }"#).unwrap(), None);
    }

    #[test]
    fn a_reply_that_is_no_word_is_an_error() {
        parse_mail_condition("[]").unwrap_err();
        parse_mail_condition(r#"{"text":"x"}"#).unwrap_err();
        parse_mail_condition(&format!(r#"{{"word":"{}"}}"#, "a".repeat(41))).unwrap_err();
    }

    #[test]
    fn the_message_names_both_sides() {
        let sample = MailSample {
            subject: "Termin".to_owned(),
            text: "Ihr Termin".to_owned(),
        };
        let message = mail_condition_user_message(&MailConditionRequest {
            sender: "praxis@example.org".to_owned(),
            fitting: vec![sample.clone()],
            others: vec![sample],
        });
        assert!(message.contains("Mails that are fitting:"));
        assert!(message.contains("Mails that are others:"));
    }
}
