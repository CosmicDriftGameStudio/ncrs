//! What "Show the mail" of a file does when the mail cannot simply be opened: a box with the
//! reason and the step that helps, the note that the file has no mail, or the small list that
//! asks which of two mails is meant. The app looks the mail up and hands the facts over; this
//! module decides what the box offers and what each step asks of the app.

use std::time::SystemTime;

use iced::Element;
use ncrs_i18n::{fill_template, Language, Msg};
use ncrs_ui_kit::file_mail_box::{
    file_mail_box, mail_box_apart, mail_box_dim, mail_box_keys, mail_box_pick, mail_box_reason,
    mail_box_steps,
};
use ncrs_ui_kit::format::clock_minutes;
use ncrs_ui_kit::kit::{Icon, Tone};
use ncrs_ui_kit::palette::Palette;

use crate::action::Action;
use crate::mail_origin::MailReceived;
use crate::mail_origin::{day_month, day_month_clock, day_month_year, received_text};
use crate::state::Panels;

/// Which way a mail stands to the file.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum MailDirection {
    /// The file came as an attachment of a mail from this sender.
    Came { sender: String },
    /// The file went by mail to this recipient.
    Went { recipient: String },
}

/// One mail of a file, with where it lies.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct MailTrace {
    /// The id of the mail in the index; a file sent by ncrs has no mail of its own there.
    pub mail: Option<i64>,
    pub direction: MailDirection,
    pub at: Option<SystemTime>,
    pub account: String,
    pub folder: String,
}

/// Why the mail cannot be opened where it lies.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum MailBlock {
    Trash,
    /// A Gmail label that is not read.
    UnreadLabel {
        label: String,
    },
    /// The server no longer has the mail; the index keeps head and text.
    Gone {
        since: Option<SystemTime>,
    },
    /// The account does not answer; `reason` is what the server said.
    Unreachable {
        reason: Option<String>,
        /// When the account was last read; the box says how old the stored mail is.
        as_of: Option<SystemTime>,
    },
}

/// The step a box offers.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum MailStep {
    ReadStoredText,
    ReadLabels,
    RemoveFromIndex,
    OpenAccounts,
}

impl MailBlock {
    fn steps(&self) -> &'static [MailStep] {
        match self {
            MailBlock::Trash => &[MailStep::ReadStoredText],
            MailBlock::UnreadLabel { .. } => &[MailStep::ReadLabels],
            MailBlock::Gone { .. } => &[MailStep::ReadStoredText, MailStep::RemoveFromIndex],
            MailBlock::Unreachable { .. } => &[MailStep::OpenAccounts, MailStep::ReadStoredText],
        }
    }
}

impl MailStep {
    fn label(self) -> Msg {
        match self {
            MailStep::ReadStoredText => Msg::FileMailBoxReadStored,
            MailStep::ReadLabels => Msg::SettingsAccountsLabelsReadTitle,
            MailStep::RemoveFromIndex => Msg::FileMailBoxRemoveStored,
            MailStep::OpenAccounts => Msg::MailViewOpenAccounts,
        }
    }
}

fn step_text(step: MailStep, block: &MailBlock, lang: Language) -> String {
    match (step, block) {
        (MailStep::ReadLabels, MailBlock::UnreadLabel { label }) => {
            fill_template(lang.text(Msg::FileMailBoxReadLabel), &[("{label}", label)])
        }
        _ => lang.text(step.label()).to_owned(),
    }
}

/// The box that is open over the panels.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum MailBox {
    /// The mail exists but cannot be opened where it lies.
    Blocked {
        name: String,
        trace: MailTrace,
        block: MailBlock,
        /// A second mail of the file, shown as a dim line: the file also went by mail.
        also: Option<Box<MailTrace>>,
    },
    /// The file neither came by mail nor went by mail.
    NoMail { name: String },
    /// The file has two mails; the user picks.
    Choose {
        name: String,
        entries: Vec<MailTrace>,
        selected: usize,
    },
}

/// What a click or key in the box sends.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum MailBoxMessage {
    Step(MailStep),
    /// The entry at this index of the list was clicked.
    Pick(usize),
    Move(isize),
    /// Enter: opens the highlighted mail of the list, or sends files by mail from the empty box.
    Confirm,
    Close,
    /// "Send by mail…" of the box that has no mail.
    SendByMail,
}

impl Panels {
    pub fn show_mail_box(&mut self, mail_box: MailBox) {
        self.mail_box = Some(mail_box);
    }

    pub fn mail_box(&self) -> Option<&MailBox> {
        self.mail_box.as_ref()
    }

    /// Runs what the box was asked; the box closes with every answer but a move in the list.
    pub fn update_mail_box(&mut self, message: MailBoxMessage) -> Vec<Action> {
        let Some(open) = self.mail_box.as_mut() else {
            return Vec::new();
        };
        match (message, open) {
            (
                MailBoxMessage::Move(delta),
                MailBox::Choose {
                    entries, selected, ..
                },
            ) => {
                let count = entries.len();
                if count > 0 {
                    *selected = (*selected as isize + delta).rem_euclid(count as isize) as usize;
                }
                return Vec::new();
            }
            (MailBoxMessage::Move(_), _) => return Vec::new(),
            _ => {}
        }
        let Some(closed) = self.mail_box.take() else {
            return Vec::new();
        };
        match (message, closed) {
            (MailBoxMessage::Close, _) => Vec::new(),
            (MailBoxMessage::Step(step), MailBox::Blocked { trace, .. }) => {
                let asked = match step {
                    MailStep::ReadStoredText => trace.mail.map(Action::ShowStoredMail),
                    MailStep::ReadLabels => Some(Action::OpenMailLabels(trace.account)),
                    MailStep::RemoveFromIndex => trace.mail.map(Action::RemoveGoneMail),
                    MailStep::OpenAccounts => Some(Action::OpenMailAccounts),
                };
                asked.into_iter().collect()
            }
            (MailBoxMessage::Pick(index), MailBox::Choose { entries, .. }) => entries
                .get(index)
                .and_then(|trace| trace.mail)
                .map(Action::ShowStoredMail)
                .into_iter()
                .collect(),
            (
                MailBoxMessage::Confirm,
                MailBox::Choose {
                    entries, selected, ..
                },
            ) => entries
                .get(selected)
                .and_then(|trace| trace.mail)
                .map(Action::ShowStoredMail)
                .into_iter()
                .collect(),
            (MailBoxMessage::SendByMail | MailBoxMessage::Confirm, MailBox::NoMail { .. }) => {
                vec![Action::SendByMail]
            }
            _ => Vec::new(),
        }
    }
}

fn trace_line(trace: &MailTrace, with_place: bool, today: SystemTime, lang: Language) -> String {
    let line = match &trace.direction {
        MailDirection::Came { sender } => received_text(
            &MailReceived {
                sender: sender.clone(),
                at: trace.at,
            },
            today,
            lang,
        ),
        MailDirection::Went { recipient } => fill_template(
            lang.text(Msg::FileMailBoxWentTo),
            &[
                ("{recipient}", recipient),
                ("{date}", &day_month_clock(trace.at, lang)),
            ],
        ),
    };
    if with_place {
        fill_template(
            lang.text(Msg::FileMailBoxCameWithAccount),
            &[("{line}", &line), ("{account}", &trace.account)],
        )
    } else {
        line
    }
}

/// The dim line on top of a blocked box: where the mail came from, and, when the account does not
/// answer, how old what is stored is.
fn first_line(trace: &MailTrace, block: &MailBlock, today: SystemTime, lang: Language) -> String {
    let line = trace_line(trace, true, today, lang);
    let MailBlock::Unreachable {
        as_of: Some(as_of), ..
    } = block
    else {
        return line;
    };
    fill_template(
        lang.text(Msg::FileMailBoxAsOf),
        &[("{line}", &line), ("{clock}", &clock_minutes(Some(*as_of)))],
    )
}

/// The entry of the list that asks which mail is meant.
fn choice_text(trace: &MailTrace, today: SystemTime, lang: Language) -> String {
    match &trace.direction {
        MailDirection::Came { sender } => fill_template(
            lang.text(Msg::FileMailBoxChoiceCame),
            &[
                ("{sender}", sender),
                ("{date}", &day_month(trace.at, lang)),
                ("{place}", &format!("{} › {}", trace.account, trace.folder)),
            ],
        ),
        MailDirection::Went { .. } => {
            let line = trace_line(trace, false, today, lang);
            format!("{line} · {}", trace.account)
        }
    }
}

/// The box as the board draws it. `send_key` is the key of "Send by mail…" as the keymap spells it.
pub fn mail_box_view<'a>(
    open: &MailBox,
    send_key: Option<String>,
    today: SystemTime,
    lang: Language,
    palette: &Palette,
) -> Element<'a, MailBoxMessage> {
    match open {
        MailBox::Blocked {
            name,
            trace,
            block,
            also,
        } => {
            let mut lines: Vec<Element<'a, MailBoxMessage>> =
                vec![mail_box_dim(first_line(trace, block, today, lang), palette)];
            lines.push(reason_line(trace, block, lang, palette));
            lines.push(mail_box_steps(
                block
                    .steps()
                    .iter()
                    .map(|&step| {
                        let tone = if step == MailStep::RemoveFromIndex {
                            Tone::Danger
                        } else {
                            Tone::Secondary
                        };
                        (
                            step_text(step, block, lang),
                            MailBoxMessage::Step(step),
                            tone,
                        )
                    })
                    .collect(),
                palette,
            ));
            if let Some(other) = also {
                lines.push(mail_box_apart(mail_box_dim(
                    trace_line(other, true, today, lang),
                    palette,
                )));
            }
            file_mail_box(name, true, lines, palette)
        }
        MailBox::NoMail { name } => file_mail_box(
            name,
            false,
            vec![
                mail_box_pick(
                    lang.text(Msg::ContextMenuMailForFile).to_owned(),
                    Some(lang.text(Msg::FileMailBoxNoMailEntry).to_owned()),
                    false,
                    None,
                    palette,
                ),
                mail_box_pick(
                    lang.text(Msg::ActionSendByMail).to_owned(),
                    send_key,
                    true,
                    Some(MailBoxMessage::SendByMail),
                    palette,
                ),
            ],
            palette,
        ),
        MailBox::Choose {
            name,
            entries,
            selected,
        } => {
            let mut lines: Vec<Element<'a, MailBoxMessage>> = vec![mail_box_dim(
                fill_template(
                    lang.text(Msg::FileMailBoxChooseTitle),
                    &[("{count}", &entries.len().to_string())],
                ),
                palette,
            )];
            lines.extend(entries.iter().enumerate().map(|(index, trace)| {
                mail_box_pick(
                    choice_text(trace, today, lang),
                    None,
                    index == *selected,
                    Some(MailBoxMessage::Pick(index)),
                    palette,
                )
            }));
            lines.push(mail_box_keys(
                vec![
                    (
                        "⏎".to_owned(),
                        lang.text(Msg::FileMailBoxOpenVerb).to_owned(),
                    ),
                    (
                        "Esc".to_owned(),
                        lang.text(Msg::DialogHintEscape).to_owned(),
                    ),
                ],
                palette,
            ));
            file_mail_box(name, true, lines, palette)
        }
    }
}

fn reason_line<'a>(
    trace: &MailTrace,
    block: &MailBlock,
    lang: Language,
    palette: &Palette,
) -> Element<'a, MailBoxMessage> {
    let dim = palette.dim_text;
    match block {
        MailBlock::Trash => mail_box_reason(
            Icon::Trash,
            dim,
            fill_template(
                lang.text(Msg::FileMailBoxInTrash),
                &[("{account}", &trace.account)],
            ),
            palette.text,
            None,
            palette,
        ),
        MailBlock::UnreadLabel { label } => mail_box_reason(
            Icon::Ban,
            dim,
            fill_template(lang.text(Msg::FileMailBoxInLabel), &[("{label}", label)]),
            palette.text,
            None,
            palette,
        ),
        MailBlock::Gone { since } => mail_box_reason(
            Icon::CircleX,
            dim,
            fill_template(
                lang.text(Msg::FileMailBoxGone),
                &[("{date}", &day_month_year(*since, lang))],
            ),
            palette.text,
            Some(lang.text(Msg::FileMailBoxGoneNote).to_owned()),
            palette,
        ),
        MailBlock::Unreachable { reason, .. } => {
            let sentence = match reason {
                Some(detail) => fill_template(
                    lang.text(Msg::FileMailBoxAccountReason),
                    &[("{account}", &trace.account), ("{reason}", detail)],
                ),
                None => fill_template(
                    lang.text(Msg::FileMailBoxUnreachable),
                    &[("{account}", &trace.account)],
                ),
            };
            mail_box_reason(
                Icon::TriangleAlert,
                palette.error,
                sentence,
                palette.error,
                Some(lang.text(Msg::FileMailBoxUnreachableNote).to_owned()),
                palette,
            )
        }
    }
}
