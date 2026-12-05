//! The AI page: the switch of Hermes, the one model he uses (on this computer
//! or on a server), what goes to a server off this computer, and how long chats stay.

use iced::alignment;
use iced::widget::{container, row, Column};

use super::index_page::{load_button, model_control, remove_model_button};
use super::*;
use crate::ai_consent::{also_needed, announced_items};
use crate::ai_server::AiCheckResult;
use crate::facts::{AiState, ModelKind};
use ncrs_ai::ConsentPurpose;
use ncrs_ai::Secret;
use ncrs_config::config::AiProviderName;
use ncrs_ui_kit::hermes_kit::{field_dropdown, MenuItem};
use ncrs_ui_kit::layout::SETTINGS_WIDE_CONTROL_WIDTH;
use ncrs_ui_kit::setting_rows::{
    matrix_control, matrix_header, matrix_mark, status_text, RowLayout,
};

const KEY_FIELD_ID: &str = "settings-ai-key";

/// The kinds of data in the order of the table: what the user meets first.
const CONSENT_ORDER: [ConsentPurpose; 4] = [
    ConsentPurpose::Mail,
    ConsentPurpose::Inbox,
    ConsentPurpose::Archive,
    ConsentPurpose::Folders,
];

pub fn ai_groups<'a>(view: &SettingsView<'a>) -> Vec<Group<'a>> {
    let lang = view.lang;
    let mut groups = vec![
        Group {
            intro: None,
            title: String::new(),
            rows: vec![hermes_switch_row(view)],
        },
        Group {
            intro: None,
            title: lang.text(Msg::SettingsAiSectionModel).to_owned(),
            rows: model_rows(view),
        },
    ];
    if view.state.server_agreed(ConsentPurpose::Inbox).is_some() {
        // A kind of data nothing sends yet has nothing to agree to.
        let shown: Vec<ConsentPurpose> = CONSENT_ORDER
            .into_iter()
            .filter(|purpose| announced_items(*purpose).next().is_some())
            .collect();
        let mut rows = Vec::new();
        if view.state.legacy_agreement_dropped() {
            rows.push(legacy_dropped_row(view));
        }
        rows.push(consent_summary_row(&shown, view));
        rows.extend(shown.iter().map(|purpose| consent_row(*purpose, view)));
        rows.push(consent_key_hints_row(view));
        groups.push(Group {
            intro: Some(lang.text(Msg::SettingsAiConsentIntro).to_owned()),
            title: lang.text(Msg::SettingsAiSectionSent).to_owned(),
            rows,
        });
    }
    groups
}

/// The caution that the agreement of an older version no longer counts.
fn legacy_dropped_row<'a>(view: &SettingsView<'a>) -> SettingRow<'a> {
    SettingRow {
        layout: RowLayout::Bare,
        ..SettingRow::text(
            String::new(),
            None,
            kit::warning_box(
                view.lang
                    .text(Msg::SettingsAiConsentLegacyDropped)
                    .to_owned(),
                view.palette,
            ),
        )
    }
}

/// How many kinds of data are agreed to for the server, with the button that
/// takes them all back; under it the effect of withdrawing and the titles of the
/// table.
fn consent_summary_row<'a>(shown: &[ConsentPurpose], view: &SettingsView<'a>) -> SettingRow<'a> {
    let (lang, palette) = (view.lang, view.palette);
    let given = shown
        .iter()
        .filter(|purpose| view.state.server_agreed(**purpose) == Some(true))
        .count();
    let host = ncrs_ai::endpoint_host(&view.state.typed_endpoint()).unwrap_or_default();
    let summary = fill_template(
        lang.text(Msg::SettingsAiConsentSummary),
        &[
            ("{given}", &given.to_string()),
            ("{total}", &shown.len().to_string()),
            ("{host}", &host),
        ],
    );
    let (count_part, host_part) = summary
        .split_once(" \u{b7} ")
        .map_or((summary.as_str(), String::new()), |(count, rest)| {
            (count, format!(" \u{b7} {rest}"))
        });
    let count_color = if given > 0 {
        palette.success
    } else {
        palette.text
    };
    let withdraw_all = (given > 0).then_some(SettingsMessage::WithdrawAllAiConsent);
    let button = kit::button(
        lang.text(Msg::SettingsAiConsentWithdrawAll),
        withdraw_all.clone(),
        Tone::Secondary,
        palette,
    );
    let summary_line = row![
        status_text(count_part.to_owned(), count_color),
        status_text(host_part, palette.dim_text),
        iced::widget::Space::new().width(iced::Length::Fill),
        button,
    ]
    .align_y(alignment::Vertical::Center);
    let table_head = matrix_header(
        [
            lang.text(Msg::SettingsAiConsentColData),
            lang.text(Msg::SettingsAiConsentColPurpose),
            lang.text(Msg::SettingsAiConsentColState),
        ],
        palette,
    );
    let control = Column::new()
        .push(summary_line)
        .push(kit::paragraph(
            lang.text(Msg::SettingsAiConsentWithdrawEffect).to_owned(),
            palette,
        ))
        .push(table_head)
        .spacing(spacing::XS);
    SettingRow {
        key: withdraw_all.map(RowKey::Press),
        layout: RowLayout::Bare,
        ..SettingRow::text(String::new(), None, control.into())
    }
}

/// The keys of the agreements, named under them.
fn consent_key_hints_row<'a>(view: &SettingsView<'a>) -> SettingRow<'a> {
    let lang = view.lang;
    let hints = [
        ("\u{2191}\u{2193}", lang.text(Msg::SettingsAiConsentKeyPick)),
        ("\u{2192}", lang.text(Msg::SettingsAiConsentKeyOpen)),
        ("\u{2190}", lang.text(Msg::SettingsAiConsentKeyClose)),
        ("\u{23ce}", lang.text(Msg::SettingsAiConsentKeyEnter)),
    ];
    SettingRow {
        layout: RowLayout::Bare,
        ..SettingRow::text(
            String::new(),
            None,
            kit::key_hint_line(&hints, view.palette),
        )
    }
}

/// The one switch of Hermes: off, no read folder is watched and no model is
/// called; on, both, with the model that is set up here.
fn hermes_switch_row<'a>(view: &SettingsView<'a>) -> SettingRow<'a> {
    let on = view.filing.hermes_on();
    let options = [
        (
            view.lang.text(Msg::SettingsHermesSwitchOn),
            change(SettingChange::HermesSwitch(true)),
        ),
        (
            view.lang.text(Msg::SettingsHermesSwitchOff),
            change(SettingChange::HermesSwitch(false)),
        ),
    ];
    let chosen = usize::from(!on);
    simple_row(
        Msg::GroupHermes,
        Some(Msg::SettingsHermesRowSwitchNote),
        kit::segmented(&options, chosen, true, view.palette),
        view.lang,
    )
    .keyed_maybe(choice_key(
        options.iter().map(|(_, message)| message.clone()).collect(),
        chosen,
    ))
}

fn model_rows<'a>(view: &SettingsView<'a>) -> Vec<SettingRow<'a>> {
    let mut rows = vec![provider_row(view)];
    match view.state.provider() {
        AiProviderName::Local => rows.push(local_model_row(view)),
        AiProviderName::Http => rows.extend(server_rows(view)),
    }
    rows
}

fn provider_row<'a>(view: &SettingsView<'a>) -> SettingRow<'a> {
    let lang = view.lang;
    let providers = [
        (Msg::SettingsProviderLocal, AiProviderName::Local),
        (Msg::SettingsProviderHttp, AiProviderName::Http),
    ];
    let options: Vec<(&str, Message)> = providers
        .iter()
        .map(|&(label, provider)| (lang.text(label), SettingsMessage::ChooseProvider(provider)))
        .collect();
    let provider = view.state.provider();
    let chosen = providers
        .iter()
        .position(|&(_, listed)| listed == provider)
        .unwrap_or_default();
    simple_row(
        Msg::SettingsRowAiProvider,
        Some(Msg::SettingsRowAiProviderNote),
        kit::segmented(&options, chosen, true, view.palette),
        lang,
    )
    .keyed_maybe(choice_key(
        options.iter().map(|(_, message)| message.clone()).collect(),
        chosen,
    ))
}

#[derive(Debug, PartialEq, Eq)]
pub enum AiButton {
    Remove,
    /// The model is on disk and only the switch is off.
    TurnOn,
    Load,
}

pub fn ai_button(ai: &AiState, model_present: bool) -> Option<AiButton> {
    match ai {
        AiState::Ready | AiState::NextStart => Some(AiButton::Remove),
        AiState::Off if model_present => Some(AiButton::TurnOn),
        AiState::Off | AiState::Missing | AiState::Failed => Some(AiButton::Load),
        AiState::Downloading | AiState::NotAllowed | AiState::OwnServer { .. } => None,
    }
}

/// How the AI stands, worded, with the colour of its word.
fn ai_state_text(ai: &AiState, view: &SettingsView<'_>) -> (String, iced::Color) {
    let (lang, palette) = (view.lang, view.palette);
    match ai {
        AiState::Off => (
            lang.text(Msg::SettingsIndexAiOff).to_owned(),
            palette.dim_text,
        ),
        AiState::Missing => (
            lang.text(Msg::SettingsIndexAiMissing).to_owned(),
            palette.text,
        ),
        AiState::Downloading => (
            lang.text(Msg::SettingsIndexAiDownloading).to_owned(),
            palette.dim_text,
        ),
        AiState::Ready => (
            lang.text(Msg::SettingsIndexAiReady).to_owned(),
            palette.success,
        ),
        AiState::OwnServer {
            failure: Some(failure),
            ..
        } => (failure.clone(), palette.error),
        AiState::OwnServer {
            model,
            failure: None,
        } => (
            fill_template(lang.text(Msg::SettingsIndexAiServer), &[("{model}", model)]),
            palette.success,
        ),
        AiState::NotAllowed => (
            lang.text(Msg::SettingsAiConsentStateMissing).to_owned(),
            palette.text,
        ),
        AiState::Failed => (
            lang.text(Msg::SettingsIndexAiFailed).to_owned(),
            palette.error,
        ),
        AiState::NextStart => (
            lang.text(Msg::SettingsIndexAiNextStart).to_owned(),
            palette.dim_text,
        ),
    }
}

/// The model on this computer: its state and the button that loads, turns on
/// or removes it.
fn local_model_row<'a>(view: &SettingsView<'a>) -> SettingRow<'a> {
    let (lang, palette) = (view.lang, view.palette);
    // Without a running module the file on disk tells whether the model is there.
    let ai = match (&view.facts.ai, view.state.ai_model_present) {
        (AiState::Missing, true) => &AiState::Ready,
        // The own server only counts once it is saved; until then this row is about the file.
        (AiState::OwnServer { .. }, present) => {
            if present {
                &AiState::Ready
            } else {
                &AiState::Missing
            }
        }
        (other, _) => other,
    };
    let (state, color) = ai_state_text(ai, view);
    let ai_kind = ai_button(ai, view.state.ai_model_present);
    let ai_press = ai_kind.as_ref().map(|kind| match kind {
        AiButton::Remove => SettingsMessage::AskRemoveModel(ModelKind::Ai),
        AiButton::TurnOn => SettingsMessage::Change(SettingChange::HermesSwitch(true)),
        AiButton::Load => SettingsMessage::OpenAiModel,
    });
    let button = ai_kind.map(|kind| match kind {
        AiButton::Remove => remove_model_button(ModelKind::Ai, view),
        AiButton::TurnOn => kit::button(
            lang.text(Msg::AiModelTurnOn),
            Some(SettingsMessage::Change(SettingChange::HermesSwitch(true))),
            Tone::Secondary,
            palette,
        ),
        AiButton::Load => load_button(SettingsMessage::OpenAiModel, view),
    });
    let mut model = simple_row(
        Msg::SettingsAiRowLocal,
        Some(Msg::SettingsIndexRowAiNote),
        model_control(state, color, button.into_iter().collect()),
        lang,
    );
    model.key = ai_press.map(RowKey::Press);
    if let Some(detail) = &view.facts.ai_detail {
        let note = lang.text(Msg::SettingsIndexRowAiNote);
        model.description = Some(format!("{note}\n{detail}"));
    }
    model
}

/// The own server: address, model, key and the buttons that test and save.
fn server_rows<'a>(view: &SettingsView<'a>) -> Vec<SettingRow<'a>> {
    let wide = |row: SettingRow<'a>| SettingRow {
        control_width: Some(SETTINGS_WIDE_CONTROL_WIDTH),
        ..row
    };
    vec![
        wide(field_row(
            SettingField::AiEndpoint,
            (
                Msg::SettingsRowAiEndpoint,
                Msg::SettingsRowAiEndpointNote,
                ENDPOINT_FIELD_ID,
            ),
            view,
        )),
        wide(with_model_menu(
            field_row(
                SettingField::AiModel,
                (
                    Msg::SettingsRowAiModelName,
                    Msg::SettingsRowAiModelNameNote,
                    MODEL_FIELD_ID,
                ),
                view,
            ),
            view,
        )),
        wide(key_row(view)),
        connection_row(view),
    ]
}

fn field_row<'a>(
    field: SettingField,
    (label, note, id): (Msg, Msg, &'static str),
    view: &SettingsView<'a>,
) -> SettingRow<'a> {
    SettingRow {
        key: Some(RowKey::Text(id)),
        problem: field_problem(field, view),
        ..simple_row(
            label,
            Some(note),
            setting_field(field, id, "", true, view),
            view.lang,
        )
    }
}

fn key_row<'a>(view: &SettingsView<'a>) -> SettingRow<'a> {
    let typed = view
        .state
        .ai_key
        .as_ref()
        .map_or("", |key| key.expose())
        .to_owned();
    SettingRow {
        key: Some(RowKey::Text(KEY_FIELD_ID)),
        ..simple_row(
            Msg::SettingsRowAiKey,
            Some(if cfg!(target_os = "macos") {
                Msg::SettingsRowAiKeyNoteMac
            } else {
                Msg::SettingsRowAiKeyNoteOther
            }),
            kit::secret_field(
                "",
                &typed,
                KEY_FIELD_ID,
                Some(|text: String| SettingsMessage::AiKey(Secret::new(text))),
                SettingsMessage::TestAiServer,
                view.palette,
            ),
            view.lang,
        )
    }
}

/// After a test that returned a list the model is picked from it; otherwise
/// it stays the text field.
fn with_model_menu<'a>(mut model: SettingRow<'a>, view: &SettingsView<'a>) -> SettingRow<'a> {
    let Some(listed) = view.state.listed_models() else {
        return model;
    };
    let current = view.state.field_text(SettingField::AiModel);
    let pick = |name: &str| SettingsMessage::Edit {
        field: SettingField::AiModel,
        text: name.to_owned(),
    };
    let mut items: Vec<MenuItem<Message>> = Vec::new();
    if current.is_empty() {
        items.push(MenuItem::new(
            view.lang.text(Msg::SettingsAiChooseModel),
            pick(""),
        ));
    } else if !listed.contains(&current) {
        items.push(MenuItem::new(current.clone(), pick(&current)));
    }
    items.extend(
        listed
            .iter()
            .map(|name| MenuItem::new(name.clone(), pick(name))),
    );
    let selected = items
        .iter()
        .position(|item| item.label == current)
        .unwrap_or_default();
    model.control = field_dropdown(SETTINGS_WIDE_CONTROL_WIDTH, &items, selected, view.palette);
    model.key = Some(dropdown_key(&items, selected));
    model
}

/// What the test found, else how the saved server answers: a line under the
/// label, and a problem in red.
fn connection_status(view: &SettingsView<'_>) -> (Option<String>, Option<String>) {
    let lang = view.lang;
    match &view.state.ai_check {
        AiCheck::Asking => (Some(lang.text(Msg::SettingsAiTestAsking).to_owned()), None),
        AiCheck::Done(AiCheckResult::Listed(models)) => (
            Some(fill_template(
                lang.text(Msg::SettingsAiTestListed),
                &[("{count}", &models.len().to_string())],
            )),
            None,
        ),
        AiCheck::Done(AiCheckResult::NotListed) => (
            Some(lang.text(Msg::SettingsAiTestNotListed).to_owned()),
            None,
        ),
        AiCheck::Done(AiCheckResult::KeyRefused) => (
            None,
            Some(lang.text(Msg::SettingsAiTestKeyRefused).to_owned()),
        ),
        AiCheck::Done(AiCheckResult::ServerError(code)) => (
            None,
            Some(fill_template(
                lang.text(Msg::SettingsAiTestServerError),
                &[("{status}", &code.to_string())],
            )),
        ),
        AiCheck::Done(AiCheckResult::NoAnswer) => (
            None,
            Some(lang.text(Msg::SettingsAiTestNoAnswer).to_owned()),
        ),
        AiCheck::Idle => match &view.facts.ai {
            AiState::OwnServer {
                failure: Some(failure),
                ..
            } if view.state.saved_provider() == AiProviderName::Http => {
                (None, Some(failure.clone()))
            }
            AiState::OwnServer { .. } if view.state.saved_provider() == AiProviderName::Http => {
                (Some(ai_state_text(&view.facts.ai, view).0), None)
            }
            _ => (None, None),
        },
    }
}

fn connection_row<'a>(view: &SettingsView<'a>) -> SettingRow<'a> {
    let (lang, palette) = (view.lang, view.palette);
    let asking = view.state.ai_check == AiCheck::Asking;
    let test = kit::button(
        lang.text(Msg::SettingsAiTest),
        (!asking).then_some(SettingsMessage::TestAiServer),
        Tone::Secondary,
        palette,
    );
    let unsaved = view.state.server_unsaved();
    let save = kit::button(
        lang.text(Msg::SettingsServerDialogSave),
        unsaved.then_some(SettingsMessage::SaveServer),
        if unsaved {
            Tone::Primary
        } else {
            Tone::Secondary
        },
        palette,
    );
    let (tested, problem) = connection_status(view);
    let description = match (unsaved, tested) {
        (true, Some(when)) => Some(format!(
            "{} \u{b7} {when}",
            lang.text(Msg::SettingsAiNotSaved)
        )),
        (true, None) => Some(lang.text(Msg::SettingsAiNotSaved).to_owned()),
        (false, shown) => shown,
    };
    SettingRow {
        description,
        problem,
        key: Some(RowKey::Buttons(vec![
            SettingsMessage::TestAiServer,
            SettingsMessage::SaveServer,
        ])),
        control_width: Some(SETTINGS_WIDE_CONTROL_WIDTH),
        ..simple_row(
            Msg::SettingsAiRowConnection,
            None,
            row![test, save]
                .spacing(spacing::M)
                .align_y(alignment::Vertical::Center)
                .into(),
            lang,
        )
    }
}

/// The agreement to send one kind of data to a server off this computer: a
/// row of the table with what it is for, the state and the button that allows
/// or takes it back.
fn consent_row<'a>(purpose: ConsentPurpose, view: &SettingsView<'a>) -> SettingRow<'a> {
    let (lang, palette) = (view.lang, view.palette);
    let agreed = view.state.server_agreed(purpose).unwrap_or(false);
    let (state, button, press) = if agreed {
        let withdraw = SettingsMessage::WithdrawAiConsent(purpose);
        let button = kit::button(
            lang.text(Msg::SettingsAiConsentWithdraw),
            Some(withdraw.clone()),
            Tone::Secondary,
            palette,
        );
        let given = status_text(
            lang.text(Msg::SettingsAiConsentStateGiven).to_owned(),
            palette.success,
        );
        (given, button, withdraw)
    } else {
        let allow = SettingsMessage::ConfirmAiConsent(purpose);
        let button = kit::button(
            lang.text(Msg::SettingsAiConsentConfirm),
            Some(allow.clone()),
            Tone::Secondary,
            palette,
        );
        let missing = status_text(
            lang.text(Msg::SettingsAiConsentStateMissing).to_owned(),
            palette.text,
        );
        (missing, button, allow)
    };
    let benefit = match purpose {
        ConsentPurpose::Inbox => Msg::SettingsAiConsentBenefitInbox,
        ConsentPurpose::Archive => Msg::SettingsAiConsentBenefitArchive,
        ConsentPurpose::Folders => Msg::SettingsAiConsentBenefitFolders,
        ConsentPurpose::Mail => Msg::SettingsAiConsentBenefitMail,
    };
    let open = view.state.consent_details_are_open(purpose);
    SettingRow {
        key: Some(RowKey::Fold {
            is_open: open,
            press,
            open: SettingsMessage::SetConsentDetails {
                purpose,
                open: true,
            },
            close: SettingsMessage::SetConsentDetails {
                purpose,
                open: false,
            },
        }),
        description: Some(lang.text(benefit).to_owned()),
        below: Some(consent_below(purpose, agreed, open, view)),
        leading: Some(matrix_mark(agreed, palette)),
        layout: RowLayout::Matrix,
        ..simple_row(
            consent_label(purpose),
            None,
            matrix_control(state, button),
            lang,
        )
    }
}

fn consent_label(purpose: ConsentPurpose) -> Msg {
    match purpose {
        ConsentPurpose::Inbox => Msg::SettingsAiConsentPurposeInbox,
        ConsentPurpose::Archive => Msg::SettingsAiConsentPurposeArchive,
        ConsentPurpose::Folders => Msg::SettingsAiConsentPurposeFolders,
        ConsentPurpose::Mail => Msg::SettingsAiConsentPurposeMail,
    }
}

/// Under the purpose of a row: what does not work without the agreement, what
/// else it needs, and the fold with the points that are sent.
fn consent_below<'a>(
    purpose: ConsentPurpose,
    agreed: bool,
    open: bool,
    view: &SettingsView<'a>,
) -> Element<'a, Message> {
    let (lang, palette) = (view.lang, view.palette);
    let mut below = Column::new().spacing(spacing::XS / 2.0);
    if !agreed {
        let without = match purpose {
            ConsentPurpose::Inbox => Msg::SettingsAiConsentWithoutInbox,
            ConsentPurpose::Archive => Msg::SettingsAiConsentWithoutArchive,
            ConsentPurpose::Folders => Msg::SettingsAiConsentWithoutFolders,
            ConsentPurpose::Mail => Msg::SettingsAiConsentWithoutMail,
        };
        below = below.push(kit::dim(lang.text(without).to_owned(), palette));
    }
    for other in also_needed(purpose) {
        let state = if view.state.server_agreed(other) == Some(true) {
            Msg::SettingsAiConsentStateGiven
        } else {
            Msg::SettingsAiConsentStateMissing
        };
        below = below.push(
            row![
                kit::paragraph(
                    fill_template(
                        lang.text(Msg::SettingsAiConsentAlsoNeeded),
                        &[("{name}", lang.text(consent_label(other)))],
                    ),
                    palette,
                ),
                kit::dim(format!("({})", lang.text(state)), palette),
            ]
            .spacing(spacing::XS),
        );
    }
    let items: Vec<Msg> = announced_items(purpose).collect();
    let label = match items.len() {
        1 => lang.text(Msg::SettingsAiConsentDetailsOne).to_owned(),
        count => fill_template(
            lang.text(Msg::SettingsAiConsentDetails),
            &[("{count}", &count.to_string())],
        ),
    };
    below = below.push(kit::disclosure(
        &label,
        open,
        SettingsMessage::SetConsentDetails {
            purpose,
            open: !open,
        },
        palette,
    ));
    if open {
        let points = items
            .into_iter()
            .fold(Column::new().spacing(spacing::XS / 2.0), |points, item| {
                points.push(kit::dim(format!("\u{2022} {}", lang.text(item)), palette))
            });
        below = below.push(container(points).padding(iced::Padding {
            left: spacing::L,
            ..iced::Padding::ZERO
        }));
    }
    below.into()
}
