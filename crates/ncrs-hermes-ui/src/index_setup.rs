//! The dialog that sets up the index: with or without encryption, or none.
//! It opens at the first start and from every button that needs the index.

use iced::keyboard::key::Named;
use iced::keyboard::Key;
use ncrs_config::config::Filing;
use ncrs_filing::filing::Phase;

use crate::message::{HermesOverviewMessage, Message};

/// The tiles of the dialog, in the order they are drawn.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SetupChoice {
    Encrypted,
    Plain,
    NoIndex,
}

impl SetupChoice {
    pub const ALL: [Self; 3] = [Self::Encrypted, Self::Plain, Self::NoIndex];

    pub fn position(self) -> usize {
        Self::ALL
            .iter()
            .position(|choice| *choice == self)
            .unwrap_or_default()
    }

    /// The tile `steps` further on, stopping at both ends.
    fn moved(self, steps: isize) -> Self {
        let last = Self::ALL.len().saturating_sub(1);
        let target = self.position().saturating_add_signed(steps).min(last);
        Self::ALL.get(target).copied().unwrap_or(self)
    }
}

/// Where the dialog stands.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SetupStage {
    Choosing,
    /// The choice is being written to the config.
    Saving(SetupChoice),
    /// Hermes is on; the index is made as soon as the module asks for it.
    Creating { encrypted: bool, started: bool },
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct IndexSetup {
    pub choice: SetupChoice,
    pub stage: SetupStage,
}

impl IndexSetup {
    pub fn new() -> Self {
        Self {
            choice: SetupChoice::Encrypted,
            stage: SetupStage::Choosing,
        }
    }

    pub fn is_choosing(&self) -> bool {
        self.stage == SetupStage::Choosing
    }

    /// An arrow key moves the chosen tile, while the choice is still open.
    pub fn step(&mut self, steps: isize) {
        if self.is_choosing() {
            self.choice = self.choice.moved(steps);
        }
    }
}

impl Default for IndexSetup {
    fn default() -> Self {
        Self::new()
    }
}

/// What the dialog sends.
#[derive(Debug, Clone, PartialEq)]
pub enum IndexSetupMessage {
    Choose(SetupChoice),
    /// An arrow key: left and up go back, right and down go on.
    Step(isize),
    Confirm,
    /// "Not now", the cross and Escape: nothing is saved, so the dialog comes
    /// back at the next start.
    Close,
    /// The config says what was chosen.
    Saved {
        choice: SetupChoice,
        result: Result<Box<Filing>, String>,
    },
}

/// Opens the dialog, unless an index is open already.
pub fn open_index_setup(hermes: &mut crate::state::Hermes) {
    let has_index = hermes
        .filing
        .as_ref()
        .is_some_and(|module| matches!(module.phase(), Phase::Ready));
    if !has_index && hermes.index_setup.is_none() {
        hermes.index_setup = Some(IndexSetup::new());
    }
}

/// What a key does in the dialog: the arrows choose a tile, Enter confirms,
/// Escape leaves it.
pub fn index_setup_key(key: &Key) -> Option<Message> {
    let send = |message| Some(Message::HermesOverview(HermesOverviewMessage::IndexSetup(message)));
    match key.as_ref() {
        Key::Named(Named::ArrowLeft | Named::ArrowUp) => send(IndexSetupMessage::Step(-1)),
        Key::Named(Named::ArrowRight | Named::ArrowDown) => send(IndexSetupMessage::Step(1)),
        Key::Named(Named::Enter) => send(IndexSetupMessage::Confirm),
        Key::Named(Named::Escape) => send(IndexSetupMessage::Close),
        _ => None,
    }
}
