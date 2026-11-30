//! The chat and the rule questions of Hermes, asked of the same server as the
//! documents. The prompts and the parsers are the ones the local model uses;
//! only the way the answer is kept to JSON differs: a local model is held to a
//! grammar, a server is asked for a JSON object and a reply that does not
//! parse is the existing parse error.

use ncrs_index::{DocumentFields, Kinds, RuleSpec};

use super::*;
use crate::chat::{
    chat_user_message, draft_user_message, folder_notes_message, mail_condition_user_message,
    parse_chat_reply, parse_draft, parse_folder_notes, parse_mail_condition, ChatIntent, ChatModel,
    ChatTurn, DraftRequest, FolderFacts, MailConditionRequest, CHAT_SYSTEM_PROMPT,
    DRAFT_SYSTEM_PROMPT, FOLDER_NOTES_PROMPT, MAIL_CONDITION_SYSTEM_PROMPT,
};
use crate::rules::{
    annotated_paths, parse_generate, parse_levels, parse_revision, prefix_text, repair_note_for,
    revise_question, ContextDocument, Levels, Mismatch, Revision, RuleRequest, RECOGNIZE_QUESTION,
};
use crate::status::{Compute, LocalModelStatus};

/// The rule prefix is a chat template for a local model: the system message
/// sits between these two markers.
const SYSTEM_OPEN: &str = "<|im_start|>system\n";
const SYSTEM_CLOSE: &str = "<|im_end|>\n<|im_start|>user\n";

fn system_of(prefix: &str) -> &str {
    prefix
        .strip_prefix(SYSTEM_OPEN)
        .and_then(|rest| rest.strip_suffix(SYSTEM_CLOSE))
        .unwrap_or(prefix)
}

fn documents_of(files: &[(String, DocumentFields)]) -> Vec<ContextDocument> {
    files
        .iter()
        .map(|(path, fields)| ContextDocument {
            fields: fields.clone(),
            folder: path.rsplit_once('/').map(|(folder, _)| folder.to_owned()),
        })
        .collect()
}

/// Rule questions show the model documents of the archive with their folders
/// and file names.
const RULE_QUESTION_NEEDS: &[ConsentPurpose] = &[ConsentPurpose::Archive, ConsentPurpose::Folders];

impl OpenAiCompatible {
    /// One question, answered as a JSON object. The usage is logged.
    fn ask_for_json(
        &self,
        system: &str,
        user: &str,
        needs: &[ConsentPurpose],
    ) -> Result<String, AiError> {
        let mut body = Json::object([
            ("model", Json::text(&self.model)),
            (
                "messages",
                Json::List(vec![
                    Json::object([
                        ("role", Json::text("system")),
                        ("content", Json::text(system)),
                    ]),
                    Json::object([("role", Json::text("user")), ("content", Json::text(user))]),
                ]),
            ),
        ]);
        self.add_response_format(&mut body, || {
            Json::object([("type", Json::text("json_object"))])
        });
        self.include_usage(&mut body);
        // The chat and the rule questions have no inbox location; the consent
        // is for the server and for each kind of data the question carries.
        if !self.may_send_all(needs) {
            let held_back = AiError::ConsentRequired(OutgoingPreview {
                endpoint: self.endpoint.origin.clone(),
                model: self.model.clone(),
                body: body.pretty(),
            });
            // Documents wait only while the inbox itself is not agreed to.
            if !self.may_send(ConsentPurpose::Inbox, Path::new("")) {
                self.remember_failure(&held_back);
            }
            return Err(held_back);
        }
        let reply = match self.post(&body.pretty()) {
            Ok(reply) => reply,
            Err(failed) => {
                self.remember_failure(&failed);
                self.account(Some(&failed));
                return Err(failed);
            }
        };
        self.log_usage(&reply);
        let content = message_content(&reply);
        self.account(content.as_ref().err());
        content
    }

    fn answer_rule_request(&self, request: &RuleRequest) -> Result<String, AiError> {
        self.ask_for_json(
            system_of(&request.prefix),
            &request.task,
            RULE_QUESTION_NEEDS,
        )
    }

    fn understand_needing(
        &self,
        turn: &ChatTurn,
        needs: &[ConsentPurpose],
    ) -> Result<ChatIntent, AiError> {
        let raw = self.ask_for_json(CHAT_SYSTEM_PROMPT, &chat_user_message(turn)?, needs)?;
        parse_chat_reply(&raw, turn)
    }

    fn recognize_with(
        &self,
        files: &[(String, DocumentFields)],
        kinds: &Kinds,
        folder_depth: Option<usize>,
        question: &str,
    ) -> Result<Levels, AiError> {
        let prefix = prefix_text(&documents_of(files), kinds);
        let paths = annotated_paths(files, kinds);
        let request = RuleRequest::recognize(&prefix, question, &paths, folder_depth);
        parse_levels(&self.answer_rule_request(&request)?)
    }
}

impl ChatModel for OpenAiCompatible {
    fn understand(&self, turn: &ChatTurn) -> Result<ChatIntent, AiError> {
        self.understand_needing(turn, &[ConsentPurpose::Archive])
    }

    fn understand_file_names(&self, turn: &ChatTurn) -> Result<ChatIntent, AiError> {
        self.understand_needing(turn, &[ConsentPurpose::Folders])
    }

    fn generate_rule(
        &self,
        description: &str,
        documents: &[ContextDocument],
        kinds: &Kinds,
    ) -> Result<RuleSpec, AiError> {
        let prefix = prefix_text(documents, kinds);
        let request = RuleRequest::generate(&prefix, description);
        parse_generate(&self.answer_rule_request(&request)?)
    }

    fn recognize_levels(
        &self,
        files: &[(String, DocumentFields)],
        kinds: &Kinds,
        folder_depth: Option<usize>,
    ) -> Result<Levels, AiError> {
        self.recognize_with(files, kinds, folder_depth, RECOGNIZE_QUESTION)
    }

    fn recognize_levels_again(
        &self,
        files: &[(String, DocumentFields)],
        kinds: &Kinds,
        folder_depth: Option<usize>,
        previous: &Levels,
        misfits: &[Mismatch],
    ) -> Result<Levels, AiError> {
        let note = repair_note_for(previous, misfits);
        self.recognize_with(
            files,
            kinds,
            folder_depth,
            &format!("{RECOGNIZE_QUESTION}\n{note}"),
        )
    }

    fn revise_levels(
        &self,
        files: &[(String, DocumentFields)],
        kinds: &Kinds,
        previous: &Levels,
        sentence: &str,
    ) -> Result<Revision, AiError> {
        let prefix = prefix_text(&documents_of(files), kinds);
        let request = RuleRequest::revise(&prefix, &revise_question(previous, sentence));
        parse_revision(&self.answer_rule_request(&request)?)
    }

    fn describe_folders(&self, folders: &[FolderFacts]) -> Result<Vec<String>, AiError> {
        let raw = self.ask_for_json(
            FOLDER_NOTES_PROMPT,
            &folder_notes_message(folders),
            &[ConsentPurpose::Folders],
        )?;
        parse_folder_notes(&raw, folders.len())
    }

    fn draft_mail(&self, request: &DraftRequest) -> Result<String, AiError> {
        let raw = self.ask_for_json(
            DRAFT_SYSTEM_PROMPT,
            &draft_user_message(request),
            &[ConsentPurpose::Mail],
        )?;
        parse_draft(&raw)
    }

    fn propose_mail_condition(
        &self,
        request: &MailConditionRequest,
    ) -> Result<Option<String>, AiError> {
        let raw = self.ask_for_json(
            MAIL_CONDITION_SYSTEM_PROMPT,
            &mail_condition_user_message(request),
            &[ConsentPurpose::Mail],
        )?;
        parse_mail_condition(&raw)
    }

    /// A server is there when it is asked; nothing is loaded here.
    fn status(&self) -> LocalModelStatus {
        LocalModelStatus::Loaded {
            name: self.model.clone(),
            memory_bytes: 0,
            compute: Compute::Cpu,
        }
    }

    fn refresh(&self) {}
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_system_message_is_what_lies_between_the_template_markers() {
        let prefix = prefix_text(&[], &Kinds::default());
        let system = system_of(&prefix);
        assert!(!system.contains("<|im_"));
        assert!(!system.is_empty());
        assert_eq!(system_of("plain"), "plain");
    }

    #[test]
    fn a_documents_folder_is_what_comes_before_the_last_slash() {
        let files = [
            ("Post/2021/a.pdf".to_owned(), DocumentFields::default()),
            ("b.pdf".to_owned(), DocumentFields::default()),
        ];
        let folders: Vec<Option<String>> = documents_of(&files)
            .into_iter()
            .map(|document| document.folder)
            .collect();
        assert_eq!(folders, vec![Some("Post/2021".to_owned()), None]);
    }
}
