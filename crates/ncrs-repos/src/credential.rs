//! The login questions of a push: git asks through the broker, the app hands
//! the question to this tab by its job number, and the dialog answers it.
//! While a question is open the keys of the list do nothing.

use iced::Task;
use ncrs_git::askpass::{self, AskRequest, PromptKind, Secret};
use ncrs_ui_kit::page::keys::PageKey;

use crate::message::{CredentialMessage, Message};
use crate::state::State;

/// A question git asked and the answer typed so far.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Credential {
    pub id: u64,
    pub prompt: String,
    pub kind: PromptKind,
    pub typed: Secret,
}

impl Credential {
    fn of(request: &AskRequest) -> Self {
        Self {
            id: request.id,
            prompt: request.prompt.clone(),
            kind: request.kind,
            typed: Secret::new(""),
        }
    }

    pub fn is_yes_or_no(&self) -> bool {
        self.kind == PromptKind::Confirm
    }

    fn answer(&self) -> Secret {
        match self.kind {
            PromptKind::Confirm => Secret::new("yes"),
            PromptKind::Text | PromptKind::Secret => self.typed.clone(),
        }
    }
}

fn show_next(state: &mut State) {
    if !state.waiting_credentials.is_empty() {
        let next = state.waiting_credentials.remove(0);
        state.credential = Some(Credential::of(&next));
    }
}

/// Esc, "Cancel" or a "no": git is told nobody answered.
fn refuse(state: &mut State) {
    if let Some(open) = state.credential.take() {
        askpass::answer(open.id, None);
        show_next(state);
    }
}

fn send(state: &mut State, id: u64) {
    let Some(open) = state.credential.as_ref().filter(|open| open.id == id) else {
        return;
    };
    if !open.is_yes_or_no() && open.typed.expose().is_empty() {
        return;
    }
    askpass::answer(open.id, Some(open.answer()));
    state.credential = None;
    show_next(state);
}

/// Git asks: the dialog opens, or the question waits behind the one that is open.
pub fn asked(state: &mut State, request: AskRequest) -> Task<Message> {
    if state.credential.is_some() {
        state.waiting_credentials.push(request);
    } else {
        state.credential = Some(Credential::of(&request));
    }
    state.page.shut().map(Message::Page)
}

pub fn update(state: &mut State, message: CredentialMessage) {
    match message {
        CredentialMessage::Typed(id, typed) => {
            if let Some(open) = state.credential.as_mut().filter(|open| open.id == id) {
                open.typed = typed;
            }
        }
        CredentialMessage::Send(id) => send(state, id),
        CredentialMessage::Cancel(id) => {
            if state.credential.as_ref().is_some_and(|open| open.id == id) {
                refuse(state);
            }
        }
    }
}

/// A key while the dialog is open. A yes or no question (an unknown host key) is refused by Enter:
/// it is the safe answer, "Connect" is the button's.
pub fn key(state: &mut State, pressed: PageKey) {
    let asks_yes_or_no = state
        .credential
        .as_ref()
        .is_some_and(Credential::is_yes_or_no);
    if pressed == PageKey::Escape || (asks_yes_or_no && pressed == PageKey::Enter) {
        refuse(state);
    }
}

#[cfg(test)]
mod tests {
    use ncrs_ui_kit::page::keys::Step;

    use super::*;
    use crate::store::Store;

    fn request(id: u64, kind: PromptKind) -> AskRequest {
        AskRequest {
            id,
            job: 1,
            prompt: "Password: ".to_owned(),
            kind,
        }
    }

    fn state() -> State {
        State::new(Store::default(), None)
    }

    fn ask(state: &mut State, request: AskRequest) {
        drop(asked(state, request));
    }

    #[test]
    fn a_second_question_waits_until_the_first_is_answered() {
        let mut state = state();
        ask(&mut state, request(10, PromptKind::Text));
        ask(&mut state, request(11, PromptKind::Secret));
        assert_eq!(state.credential.as_ref().map(|open| open.id), Some(10));
        update(&mut state, CredentialMessage::Typed(10, Secret::new("me")));
        update(&mut state, CredentialMessage::Send(10));
        assert_eq!(state.credential.as_ref().map(|open| open.id), Some(11));
    }

    #[test]
    fn an_empty_answer_to_a_text_question_stays_unsent() {
        let mut state = state();
        ask(&mut state, request(10, PromptKind::Secret));
        update(&mut state, CredentialMessage::Send(10));
        assert!(state.credential.is_some());
    }

    #[test]
    fn enter_leaves_a_question_for_a_password_open_and_escape_refuses_it() {
        let mut state = state();
        ask(&mut state, request(10, PromptKind::Secret));
        key(&mut state, PageKey::Enter);
        key(&mut state, PageKey::Move(Step::Down));
        assert!(state.credential.is_some());
        key(&mut state, PageKey::Escape);
        assert!(state.credential.is_none());
    }

    #[test]
    fn enter_refuses_a_yes_or_no_question() {
        let mut state = state();
        ask(&mut state, request(10, PromptKind::Confirm));
        key(&mut state, PageKey::Enter);
        assert!(state.credential.is_none());
    }
}
