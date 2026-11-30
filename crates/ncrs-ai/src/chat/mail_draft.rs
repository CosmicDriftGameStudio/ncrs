//! The question that has the model write the text of a mail: a reply to a
//! mail, or the few lines that go with files. It answers with the text only;
//! the subject, the recipients and the attachments are the form's, and what is
//! sent is what the person reads and edits first.

use jsonc_parser::{parse_to_value, JsonValue, ParseOptions};
use ncrs_index::KindLanguage;

use crate::error::AiError;

/// The longest text taken from a reply, in characters.
pub const MAX_DRAFT_CHARS: usize = 4000;
/// How much of the replied mail the model is shown, in characters.
const MAX_REPLIED_CHARS: usize = 6000;
/// The most attachment names that are told.
const MAX_ATTACHMENT_NAMES: usize = 20;

pub const DRAFT_SYSTEM_PROMPT: &str = "You write the text of an e-mail for a person who will read and edit it before it is sent. You get the wish of the person in a few words, who it is from and to, the subject, the mail that is answered (if there is one) and the names of the files that are attached (if there are any). Write the body text only: no subject line, no recipients, no placeholders. Write in the language of the mail that is answered; without one, in the language of the wish. Use only what the wish and the mail say: never invent facts, dates, amounts, promises or names. Be brief and polite, greet with the name of the other person if it is known and end with \"Viele Grüße\" (German) or \"Best regards\" (English) followed by the sender's name if it is known. Reply with exactly one JSON object {\"text\":\"...\"}.";

/// What the model is told about the mail it writes.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DraftRequest {
    /// Who writes, as the mail shows it.
    pub from_name: String,
    /// Who the mail goes to, as the form shows it.
    pub to: String,
    pub subject: String,
    /// The text of the mail that is answered, without its quote marks.
    pub replied_text: Option<String>,
    pub attachment_names: Vec<String>,
    /// What the person wants the mail to say.
    pub wish: String,
    /// The language of the app, for a mail that answers nothing.
    pub lang: KindLanguage,
}

/// The user message: the facts, then the wish, the part the person typed last.
pub fn draft_user_message(request: &DraftRequest) -> String {
    let language = match request.lang {
        KindLanguage::English => "English",
        KindLanguage::German => "German",
    };
    let mut message = format!(
        "From: {}\nTo: {}\nSubject: {}\nLanguage of the app: {language}\n",
        request.from_name, request.to, request.subject
    );
    if !request.attachment_names.is_empty() {
        let names: Vec<&str> = request
            .attachment_names
            .iter()
            .take(MAX_ATTACHMENT_NAMES)
            .map(String::as_str)
            .collect();
        message.push_str(&format!("Attached files: {}\n", names.join(", ")));
    }
    if let Some(replied) = &request.replied_text {
        let shown: String = replied.chars().take(MAX_REPLIED_CHARS).collect();
        message.push_str(&format!("Mail that is answered:\n{shown}\n"));
    }
    message.push_str(&format!("Wish of the person: {}", request.wish));
    message
}

/// One JSON object with the text; the model cannot write anything else.
pub fn draft_grammar() -> String {
    r#"root ::= "{" ws "\"text\"" ws ":" ws string ws "}"
string ::= "\"" char+ "\""
ws ::= [ \t\n]{0,2}
char ::= [^"\\\x7F\x00-\x1F] | "\\" (["\\/bfnrt] | "u" [0-9a-fA-F]{4})
"#
    .to_owned()
}

/// The text of a reply, with its line breaks, or the reason it is no use. A
/// text that is cut short is not taken: half a mail is worse than none.
pub fn parse_draft(raw: &str) -> Result<String, AiError> {
    let parsed = parse_to_value(raw, &ParseOptions::default())
        .map_err(|_syntax| AiError::BadReply("not valid JSON"))?;
    let Some(JsonValue::Object(reply)) = parsed else {
        return Err(AiError::BadReply("not a JSON object"));
    };
    let text = reply
        .get_string("text")
        .ok_or(AiError::BadReply("no text"))?;
    let printable: String = text
        .chars()
        .filter(|character| *character == '\n' || !character.is_control())
        .collect();
    let trimmed = printable.trim();
    if trimmed.is_empty() {
        return Err(AiError::BadReply("the text is empty"));
    }
    if trimmed.chars().count() > MAX_DRAFT_CHARS {
        return Err(AiError::BadReply("the text is too long"));
    }
    Ok(trimmed.to_owned())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn request() -> DraftRequest {
        DraftRequest {
            from_name: "Marc".to_owned(),
            to: "Anna <anna@example.org>".to_owned(),
            subject: "Re: Rechnung".to_owned(),
            replied_text: Some("Bitte um Rückmeldung.".to_owned()),
            attachment_names: vec!["rechnung.pdf".to_owned()],
            wish: "danke sagen, kommt Freitag".to_owned(),
            lang: KindLanguage::German,
        }
    }

    #[test]
    fn the_message_holds_the_facts_and_ends_with_the_wish() {
        let message = draft_user_message(&request());
        assert!(message.contains("To: Anna <anna@example.org>"));
        assert!(message.contains("Attached files: rechnung.pdf"));
        assert!(message.contains("Mail that is answered:\nBitte um Rückmeldung."));
        assert!(message.ends_with("Wish of the person: danke sagen, kommt Freitag"));
    }

    #[test]
    fn a_mail_without_a_replied_text_or_files_tells_neither() {
        let message = draft_user_message(&DraftRequest {
            replied_text: None,
            attachment_names: Vec::new(),
            ..request()
        });
        assert!(!message.contains("answered"));
        assert!(!message.contains("Attached"));
    }

    #[test]
    fn the_grammar_allows_one_text_object_only() {
        let grammar = draft_grammar();
        assert!(grammar.starts_with("root ::= \"{\" ws \"\\\"text\\\"\""));
        assert!(grammar.contains("string ::="));
        assert!(!grammar.contains("subject"));
    }

    /// A model that implements nothing beyond what the trait requires.
    #[derive(Debug)]
    struct Bare;

    impl crate::chat::ChatModel for Bare {
        fn understand(
            &self,
            _turn: &crate::chat::ChatTurn,
        ) -> Result<crate::chat::ChatIntent, AiError> {
            Err(AiError::Model("bare"))
        }
        fn generate_rule(
            &self,
            _description: &str,
            _documents: &[crate::rules::ContextDocument],
            _kinds: &ncrs_index::Kinds,
        ) -> Result<ncrs_index::RuleSpec, AiError> {
            Err(AiError::Model("bare"))
        }
        fn recognize_levels(
            &self,
            _files: &[(String, ncrs_index::DocumentFields)],
            _kinds: &ncrs_index::Kinds,
            _folder_depth: Option<usize>,
        ) -> Result<crate::rules::Levels, AiError> {
            Err(AiError::Model("bare"))
        }
        fn recognize_levels_again(
            &self,
            _files: &[(String, ncrs_index::DocumentFields)],
            _kinds: &ncrs_index::Kinds,
            _folder_depth: Option<usize>,
            _previous: &crate::rules::Levels,
            _misfits: &[crate::rules::Mismatch],
        ) -> Result<crate::rules::Levels, AiError> {
            Err(AiError::Model("bare"))
        }
        fn revise_levels(
            &self,
            _files: &[(String, ncrs_index::DocumentFields)],
            _kinds: &ncrs_index::Kinds,
            _previous: &crate::rules::Levels,
            _sentence: &str,
        ) -> Result<crate::rules::Revision, AiError> {
            Err(AiError::Model("bare"))
        }
        fn status(&self) -> crate::status::LocalModelStatus {
            crate::status::LocalModelStatus::NotDownloaded
        }
        fn refresh(&self) {}
    }

    #[test]
    fn a_model_that_cannot_write_mails_says_so() {
        use crate::chat::ChatModel as _;
        Bare.draft_mail(&request()).unwrap_err();
    }

    #[test]
    fn the_testing_model_returns_its_set_text_and_remembers_what_it_was_asked() {
        use crate::chat::ChatModel as _;
        let model = crate::testing::ScriptedChatModel::new(
            crate::status::LocalModelStatus::NotDownloaded,
            [],
        );
        model.push_draft(Ok("Hallo Anna,\n\nDanke."));
        assert_eq!(
            model.draft_mail(&request()),
            Ok("Hallo Anna,\n\nDanke.".to_owned())
        );
        assert_eq!(model.drafted(), vec![request()]);
        model.draft_mail(&request()).unwrap_err();
    }

    #[test]
    fn the_text_keeps_its_line_breaks() {
        let text = parse_draft(r#"{"text":"Hallo Anna,\n\nDanke.\n\nViele Grüße"}"#);
        assert_eq!(text, Ok("Hallo Anna,\n\nDanke.\n\nViele Grüße".to_owned()));
    }

    #[test]
    fn an_empty_missing_or_endless_text_is_no_use() {
        parse_draft(r#"{"text":"  "}"#).unwrap_err();
        parse_draft(r#"{"body":"x"}"#).unwrap_err();
        parse_draft("nonsense").unwrap_err();
        let endless = format!(r#"{{"text":"{}"}}"#, "a".repeat(MAX_DRAFT_CHARS + 1));
        parse_draft(&endless).unwrap_err();
    }
}
