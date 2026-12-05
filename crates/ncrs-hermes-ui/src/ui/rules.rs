//! The dialog in which one rule is made or changed, and the question before
//! one is removed. Pure view over [`RulesPage`].

use chrono::NaiveDate;
use iced::widget::{Column, Row};
use iced::{alignment, Element, Length, Size};
use ncrs_config::config::{Filing, TargetSetting};
use ncrs_config::palette::Palette;
use ncrs_filing::rules_work::SortTryState;
use ncrs_i18n::{fill_template, Language, Msg};
use ncrs_index::{ConditionKind, DocumentFields, Kinds, RuleStage, UNCHANGED_OKS_FOR_AUTOMATIC};
use ncrs_intake::{
    block_label, closest_block, pattern_sentence, render_pattern_in, unknown_placeholder,
    FILING_PLACEHOLDERS,
};
use ncrs_ui_kit::format;
use ncrs_ui_kit::frame::{DialogSize, Frame, KeyHints, PageHint};
use ncrs_ui_kit::hermes_kit::{self as page_kit, ChipKind, MenuItem, GAP_S, GAP_XS};
use ncrs_ui_kit::kit::{self, ErrorBlock, PatternField, Tone};

use super::block_hint::{block_hint, blocks_legend};
use super::condition_editor::{
    add_condition_link, combinator_choice, condition_editor_rows, ConditionHost,
};
use super::{mail_confirm, rule_try};
use crate::message::{Message, RuleFormMessage, RulesMessage};
use crate::rule_form::{chip_text, RuleForm, RuleFormTarget, TryStatus};
use crate::rules_page::{conditions_text, rule_title, RulesPage};

const TARGET_DROPDOWN_WIDTH: f32 = 320.0;

/// While a red place is left, Enter in a field goes to the next one.
const NEXT_RED_HINT: &[PageHint] = &[PageHint {
    key: "⏎",
    verb: Msg::RulesFormNextRed,
}];

pub const NAME_FIELD_ID: &str = "rule-form-name";
pub const TAG_FIELD_ID: &str = "rule-form-tag";
pub const SUBFOLDER_FIELD_ID: &str = "rule-form-subfolder";
pub const PATTERN_FIELD_ID: &str = "rule-form-pattern";
pub const MAIL_MOVE_FIELD_ID: &str = "rule-form-mail-move";

fn send(message: RulesMessage) -> Message {
    Message::Rules(message)
}

pub(in crate::ui) fn send_form(message: RuleFormMessage) -> Message {
    send(RulesMessage::Form(message))
}

pub(in crate::ui) fn problem_text(raw_detail: &str, lang: Language) -> String {
    let detail = if raw_detail == ncrs_core::INDEX_NOT_OPEN {
        lang.text(Msg::IndexNotOpen)
    } else {
        raw_detail
    };
    fill_template(lang.text(Msg::RulesProblemFailed), &[("{detail}", detail)])
}

/// The dialog that is up: the question before a rule is deleted, or the
/// form of a rule.
pub fn dialog<'a>(
    state: &'a RulesPage,
    filing: &Filing,
    window: Size,
    lang: Language,
    palette: &Palette,
) -> Option<Element<'a, Message>> {
    if state.is_confirming_delete() {
        return Some(delete_dialog(state, window, lang, palette));
    }
    let form = state.form()?;
    if form.confirming_automatic {
        return Some(automatic_dialog(form, window, lang, palette));
    }
    Some(form_dialog(state, form, filing, window, lang, palette))
}

/// The question whether the rule in the form is removed; `None` while that
/// cannot be asked.
fn remove_message(state: &RulesPage, form: &RuleForm) -> Option<RulesMessage> {
    let index = state.edited_index()?;
    (!state.is_busy() && !form.saving).then_some(RulesMessage::AskDelete(index))
}

fn delete_dialog<'a>(
    state: &RulesPage,
    window: Size,
    lang: Language,
    palette: &Palette,
) -> Element<'a, Message> {
    let (name, conditions) = state
        .selected()
        .map(|listed| {
            (
                listed
                    .rule
                    .spec
                    .name
                    .clone()
                    .filter(|name| !name.is_empty()),
                conditions_text(&listed.rule.spec, lang, state.kinds()),
            )
        })
        .unwrap_or_default();
    let question = match name {
        Some(rule_name) => fill_template(
            lang.text(Msg::RulesDeleteQuestion),
            &[("{name}", &rule_name), ("{conditions}", &conditions)],
        ),
        None => fill_template(
            lang.text(Msg::RulesDeleteQuestionUnnamed),
            &[("{conditions}", &conditions)],
        ),
    };
    let mut body = Column::new().spacing(GAP_S);
    if let Some(detail) = state.problem() {
        body = body.push(page_kit::error_line(problem_text(detail, lang), palette));
    }
    body = body.push(kit::paragraph(question, palette));
    Frame::new(
        lang.text(Msg::RulesDeleteConfirm),
        body,
        DialogSize::Small,
        window,
        lang,
        palette,
    )
    .buttons(vec![
        kit::button(
            lang.text(Msg::RulesCancel),
            Some(send(RulesMessage::CancelDelete)),
            Tone::Secondary,
            palette,
        ),
        kit::button(
            lang.text(Msg::RulesDeleteConfirm),
            Some(send(RulesMessage::ConfirmDelete)),
            Tone::Danger,
            palette,
        ),
    ])
    .on_close(send(RulesMessage::CancelDelete))
    .hints(KeyHints {
        enter: false,
        tab: false,
    })
    .into_element()
}

fn form_dialog<'a>(
    state: &'a RulesPage,
    form: &'a RuleForm,
    filing: &Filing,
    window: Size,
    lang: Language,
    palette: &Palette,
) -> Element<'a, Message> {
    if let Some(proposal) = &form.mail_proposal {
        return mail_confirm::dialog(state, form, proposal, filing, lang, palette);
    }
    let title = match form.target {
        RuleFormTarget::FromSuggestion(_) => Msg::RulesFormTitleConfirm,
        RuleFormTarget::New | RuleFormTarget::FromDocument => Msg::RulesFormTitleNew,
        RuleFormTarget::Edit(_) => Msg::HermesPagesRuleTitleEdit,
    };
    let save_label = match form.target {
        RuleFormTarget::FromSuggestion(_) => Msg::RuleSuggestionsConfirm,
        RuleFormTarget::New | RuleFormTarget::FromDocument | RuleFormTarget::Edit(_) => {
            Msg::RulesFormSave
        }
    };
    let mut body = Column::new().spacing(GAP_S);
    if let Some(detail) = state.problem().filter(|_| form.failure.is_none()) {
        body = body.push(page_kit::error_line(problem_text(detail, lang), palette));
    }
    let name_placeholder = match &form.target {
        RuleFormTarget::Edit(rule) => Some(rule_title(&rule.spec, lang, state.kinds()))
            .filter(|auto_title| !auto_title.is_empty()),
        _ => None,
    }
    .filter(|_| form.name.is_empty())
    .unwrap_or_else(|| lang.text(Msg::RulesFormNamePlaceholder).to_owned());
    for element in form_rows(form, filing, &name_placeholder, lang, palette) {
        body = body.push(element);
    }
    for element in rule_try::try_rows(form, filing, lang, palette) {
        body = body.push(element);
    }
    let errors = form.error_count();
    let remove_button = state.edited_index().map(|_| {
        kit::button(
            lang.text(Msg::RulesFormRemove),
            remove_message(state, form).map(send),
            Tone::Danger,
            palette,
        )
    });
    let mut frame = Frame::new(
        lang.text(title),
        body,
        DialogSize::Board,
        window,
        lang,
        palette,
    );
    if let Some(remove) = remove_button {
        frame = frame.start_buttons(vec![remove]);
    }
    if errors > 0 {
        frame = frame.page_hints(NEXT_RED_HINT);
    }
    frame
        .buttons(
            (!form.is_changed())
                .then(|| kit::dim(lang.text(Msg::RulesFormUnchanged), palette))
                .into_iter()
                .chain((errors > 0).then(|| error_count_text(errors, lang, palette)))
                .chain([
                    kit::button(
                        lang.text(if form.is_changed() {
                            Msg::RulesFormCancel
                        } else {
                            Msg::DialogClose
                        }),
                        Some(send_form(RuleFormMessage::Cancel)),
                        Tone::Secondary,
                        palette,
                    ),
                    kit::button(
                        lang.text(save_label),
                        (form.is_changed() && !form.saving && errors == 0)
                            .then(|| send_form(RuleFormMessage::Save)),
                        Tone::Primary,
                        palette,
                    ),
                ])
                .collect(),
        )
        .on_close(send_form(RuleFormMessage::Cancel))
        .hints(KeyHints {
            enter: false,
            tab: false,
        })
        .into_element()
}

fn error_count_text<'a>(errors: usize, lang: Language, palette: &Palette) -> Element<'a, Message> {
    let text = if errors == 1 {
        lang.text(Msg::RulesFormErrorsOne).to_owned()
    } else {
        fill_template(
            lang.text(Msg::RulesFormErrorsOther),
            &[("{count}", &errors.to_string())],
        )
    };
    kit::error_line(text, palette)
}

fn form_rows<'a>(
    form: &'a RuleForm,
    filing: &Filing,
    name_placeholder: &str,
    lang: Language,
    palette: &Palette,
) -> Vec<Element<'a, Message>> {
    let problems = form.problems();
    let save = send_form(RuleFormMessage::Save);
    let host = ConditionHost {
        wrap: |edit| send_form(RuleFormMessage::Condition(edit)),
        on_submit: &save,
        lang,
        palette,
    };
    let mut rows: Vec<Element<'a, Message>> = Vec::new();
    if let Some(detail) = &form.failure {
        rows.push(page_kit::error_line(problem_text(detail, lang), palette));
    }
    rows.push(page_kit::form_row(
        lang.text(Msg::RulesFormName),
        page_kit::text_field(
            name_placeholder,
            &form.name,
            NAME_FIELD_ID,
            Some(|typed| send_form(RuleFormMessage::Name(typed))),
            save.clone(),
            palette,
        ),
        None,
        palette,
    ));

    rows.push(page_kit::section(
        lang.text(Msg::ConditionEditorHeading),
        palette,
    ));
    if form.conditions.rows.len() > 1 {
        rows.push(full_width(
            combinator_choice(form.conditions.combinator, &host),
            None,
        ));
    }
    let condition_rows = condition_editor_rows(&form.conditions, &host);
    let last = condition_rows.len().saturating_sub(1);
    for (position, (problem, control)) in condition_rows.into_iter().enumerate() {
        let missing = (position == last && problems.no_condition)
            .then(|| ErrorBlock::plain(lang.text(Msg::RulesFormProblemNoCondition)));
        let note = problem
            .or(missing)
            .map(|block| kit::error_block(block, palette));
        rows.push(full_width(control, note));
    }
    if form.conditions.rows.is_empty() {
        rows.push(full_width(
            page_kit::hint(lang.text(Msg::ConditionEditorEmpty), palette),
            problems.no_condition.then(|| {
                page_kit::error_line(lang.text(Msg::RulesFormProblemNoCondition), palette)
            }),
        ));
    }
    rows.push(full_width(
        add_condition_link(&form.conditions, &host),
        Some(page_kit::hint(lang.text(Msg::ConditionEditorHelp), palette)),
    ));

    rows.push(page_kit::section(lang.text(Msg::SortingRuleThen), palette));
    rows.push(destination_row(form, filing, lang, palette));
    rows.push(subfolder_row(form, filing, lang, palette));
    rows.push(pattern_row(form, lang, palette));
    rows.push(tags_row(form, lang, palette));
    rows.push(stage_row(form, lang, palette));
    rows.push(mail_fold(form, lang, palette));
    if form.mail_open {
        rows.push(mail_move_row(form, lang, palette));
    }
    rows
}

/// The head of "Für Mails": the arrow and the title open and close it, the dim words say what is
/// inside.
fn mail_fold<'a>(form: &RuleForm, lang: Language, palette: &Palette) -> Element<'a, Message> {
    let arrow = if form.mail_open { "▾" } else { "▸" };
    let summary = if form.mail_open {
        form.asks_about_mail()
            .then(|| lang.text(Msg::RulesFormMailOpenBecause).to_owned())
    } else if form.mail_move_on && !form.mail_move_to.trim().is_empty() {
        Some(fill_template(
            lang.text(Msg::RulesFormMailMoves),
            &[("{folder}", form.mail_move_to.trim())],
        ))
    } else {
        Some(lang.text(Msg::RulesFormMailStays).to_owned())
    };
    let mut head = Row::new()
        .push(page_kit::link(
            &format!("{arrow} {}", lang.text(Msg::RulesFormMailSection)),
            Some(send_form(RuleFormMessage::ToggleMailSection)),
            palette,
        ))
        .spacing(GAP_S)
        .align_y(alignment::Vertical::Center);
    if let Some(words) = summary {
        head = head.push(page_kit::value_dim(format!("· {words}"), palette));
    }
    head.into()
}

/// A control over the whole width of the dialog, with its note under it: the
/// conditions need the room that a label column would take.
fn full_width<'a>(
    control: Element<'a, Message>,
    note: Option<Element<'a, Message>>,
) -> Element<'a, Message> {
    let mut column = Column::new()
        .push(control)
        .spacing(GAP_XS)
        .width(Length::Fill);
    if let Some(extra) = note {
        column = column.push(extra);
    }
    column.into()
}

/// The folder a mail is moved to: a choice of the folders of its account, or a field to type it
/// in while none is known.
pub(in crate::ui) fn mail_folder_control<'a>(
    form: &RuleForm,
    width: f32,
    lang: Language,
    palette: &Palette,
) -> Element<'a, Message> {
    let typed = form.mail_move_to.trim();
    if form.mail_folders.is_empty() {
        return page_kit::text_field(
            lang.text(Msg::RulesFormMailMoveToPlaceholder),
            &form.mail_move_to,
            MAIL_MOVE_FIELD_ID,
            Some(|moved_to| send_form(RuleFormMessage::MailMoveTo(moved_to))),
            send_form(RuleFormMessage::Save),
            palette,
        );
    }
    let choose = |folder: &str| send_form(RuleFormMessage::MailMoveTo(folder.to_owned()));
    let mut items: Vec<MenuItem<Message>> = Vec::new();
    let mut selected = 0;
    if typed.is_empty() {
        items.push(MenuItem::new(
            lang.text(Msg::RulesFormMailMoveToPlaceholder).to_owned(),
            choose(""),
        ));
    } else if !form
        .mail_folders
        .iter()
        .any(|choice| choice.folder == typed)
    {
        items.push(MenuItem::new(
            format::folder_name_shown(typed, lang),
            choose(typed),
        ));
    }
    for choice in &form.mail_folders {
        if choice.folder == typed {
            selected = items.len();
        }
        items.push(MenuItem::new(
            format::folder_name_shown(&choice.label, lang),
            choose(&choice.folder),
        ));
    }
    page_kit::field_dropdown(width, &items, selected, palette)
}

/// "Mail danach verschieben nach": the folder of the mail account; the mail is
/// never deleted.
fn mail_move_row<'a>(form: &RuleForm, lang: Language, palette: &Palette) -> Element<'a, Message> {
    page_kit::form_row(
        lang.text(Msg::RulesFormMailMoveTo),
        mail_folder_control(form, TARGET_DROPDOWN_WIDTH, lang, palette),
        Some(page_kit::hint(
            lang.text(Msg::RulesFormMailMoveToHint).to_owned(),
            palette,
        )),
        palette,
    )
}

/// "Stufe": with OK, or by itself.
fn stage_row<'a>(form: &RuleForm, lang: Language, palette: &Palette) -> Element<'a, Message> {
    let note = match form.stage {
        RuleStage::WithOk => fill_template(
            lang.text(Msg::RulesFormStageNote),
            &[
                (
                    "{done}",
                    &form
                        .unchanged_oks
                        .min(UNCHANGED_OKS_FOR_AUTOMATIC)
                        .to_string(),
                ),
                ("{of}", &UNCHANGED_OKS_FOR_AUTOMATIC.to_string()),
            ],
        ),
        RuleStage::Automatic => String::new(),
    };
    let means = match form.stage {
        RuleStage::WithOk => Msg::RulesFormStageWithOkMeans,
        RuleStage::Automatic => Msg::RulesFormStageAutomaticNote,
    };
    let switch = kit::focusable_segmented(
        &[
            (
                lang.text(Msg::RulesStageWithOk),
                send_form(RuleFormMessage::SetStage(RuleStage::WithOk)),
            ),
            (
                lang.text(Msg::RulesStageAutomatic),
                send_form(RuleFormMessage::SetStage(RuleStage::Automatic)),
            ),
        ],
        usize::from(form.stage == RuleStage::Automatic),
        true,
        false,
        palette,
    );
    let control = page_kit::cell(vec![switch, page_kit::hint(lang.text(means), palette)]);
    let note_hint = (form.stage == RuleStage::WithOk).then(|| page_kit::hint(note, palette));
    page_kit::form_row(lang.text(Msg::RulesFormStage), control, note_hint, palette)
}

/// "Trotzdem automatisch": the rule has fewer OKs behind it than Hermes wants
/// before it runs by itself.
fn automatic_dialog<'a>(
    form: &RuleForm,
    window: Size,
    lang: Language,
    palette: &Palette,
) -> Element<'a, Message> {
    let question = fill_template(
        lang.text(Msg::RulesAutomaticConfirmQuestion),
        &[
            ("{done}", &form.unchanged_oks.to_string()),
            ("{of}", &UNCHANGED_OKS_FOR_AUTOMATIC.to_string()),
        ],
    );
    Frame::new(
        lang.text(Msg::RulesAutomaticConfirmTitle),
        Column::new().push(kit::paragraph(question, palette)),
        DialogSize::Small,
        window,
        lang,
        palette,
    )
    .buttons(vec![
        kit::button(
            lang.text(Msg::RulesCancel),
            Some(send_form(RuleFormMessage::CancelAutomatic)),
            Tone::Secondary,
            palette,
        ),
        kit::button(
            lang.text(Msg::RulesAutomaticConfirmAnyway),
            Some(send_form(RuleFormMessage::ConfirmAutomatic)),
            Tone::Primary,
            palette,
        ),
    ])
    .on_close(send_form(RuleFormMessage::CancelAutomatic))
    .hints(KeyHints {
        enter: false,
        tab: false,
    })
    .into_element()
}

fn tags_row<'a>(form: &RuleForm, lang: Language, palette: &Palette) -> Element<'a, Message> {
    let mut items: Vec<Element<'a, Message>> = form
        .tags
        .iter()
        .map(|tag| {
            page_kit::chip(
                tag,
                ChipKind::Own,
                Some(send_form(RuleFormMessage::RemoveTag(tag.clone()))),
                palette,
            )
        })
        .collect();
    if form.tag_input_open {
        items.push(page_kit::text_field(
            lang.text(Msg::RulesFormTagsAdd),
            &form.tag_input,
            TAG_FIELD_ID,
            Some(|typed| send_form(RuleFormMessage::TagInput(typed))),
            send_form(RuleFormMessage::AddTag),
            palette,
        ));
    } else {
        items.push(kit::button(
            lang.text(Msg::RulesFormTagsAdd),
            Some(send_form(RuleFormMessage::OpenTagInput)),
            Tone::Secondary,
            palette,
        ));
        items.push(page_kit::value_dim(
            lang.text(Msg::RulesFormTagsOptional),
            palette,
        ));
    }
    page_kit::form_row(
        lang.text(Msg::RulesFormTags),
        Row::with_children(items)
            .spacing(GAP_S)
            .align_y(alignment::Vertical::Center)
            .wrap()
            .vertical_spacing(GAP_XS)
            .into(),
        None,
        palette,
    )
}

fn real_result(form: &RuleForm) -> Option<String> {
    let from_trial = match &form.live_try.status {
        TryStatus::Ready(tried) => tried.rows.iter().find_map(|row| match &row.state {
            SortTryState::Filed(path) => Some(path.display().to_string()),
            _ => None,
        }),
        _ => None,
    };
    from_trial.or_else(|| first_mail_file(form))
}

/// The line under the pattern: "Ergebnis" for a file the trial really sorted, "Beispiel" for the
/// made-up document, so an invented path is not read as a result.
fn pattern_preview(form: &RuleForm, lang: Language) -> Option<String> {
    match real_result(form) {
        Some(path) => Some(fill_template(
            lang.text(Msg::SortingPatternResult),
            &[("{path}", &path)],
        )),
        None => example_path(form, lang)
            .map(|path| fill_template(lang.text(Msg::SortingPatternExample), &[("{path}", &path)])),
    }
}

/// The first attachment the dry run over the mails would file, below its target folder.
fn first_mail_file(form: &RuleForm) -> Option<String> {
    let Some(Ok(tried)) = &form.mail_try else {
        return None;
    };
    let planned = tried.mails.iter().find_map(|mail| mail.files.first())?;
    let below_target = planned
        .file
        .strip_prefix(&planned.target_folder)
        .unwrap_or(&planned.file);
    Some(if form.mail_proposal.is_some() {
        format!("{}/{}", planned.target_name, below_target.display())
    } else {
        below_target.display().to_string()
    })
}

/// The sender of the example document is the one the rule asks for, so the preview
/// matches the conditions next to it.
fn example_sender(form: &RuleForm, lang: Language) -> String {
    form.conditions
        .rows
        .iter()
        .find(|condition| condition.kind == ConditionKind::Sender && !condition.negated)
        .map(|condition| condition.value.trim())
        .filter(|value| !value.is_empty())
        .map_or_else(
            || lang.text(Msg::FilingPiecesExampleSender).to_owned(),
            str::to_owned,
        )
}

fn example_path(form: &RuleForm, lang: Language) -> Option<String> {
    let full_pattern = form.full_pattern();
    let pattern = if form.pattern.trim().is_empty() {
        form.pattern.as_str()
    } else {
        full_pattern.as_str()
    };
    let fields = DocumentFields {
        sender: Some(example_sender(form, lang)),
        recipient: Some(lang.text(Msg::FilingPiecesExampleRecipient).to_owned()),
        kind: Some(lang.text(Msg::FilingPiecesExampleKind).to_owned()),
        date: NaiveDate::from_ymd_opt(2026, 3, 9),
        number: Some("RE-42".to_owned()),
        ..DocumentFields::default()
    };
    let path = render_pattern_in(pattern, &fields, &Kinds::built_in(lang.kind_language()))?;
    let parts: Vec<_> = path
        .components()
        .map(|part| part.as_os_str().to_string_lossy())
        .collect();
    Some(format!("{}.pdf", parts.join("/")))
}

/// "T2 · Company": the chip's number and what the target is called.
fn target_label(index: usize, setting: &TargetSetting, lang: Language) -> String {
    let target = &setting.target;
    let name = if target.name.is_empty() {
        target
            .path
            .file_name()
            .map_or_else(String::new, |last| last.to_string_lossy().into_owned())
    } else {
        target.name.clone()
    };
    format!("{} · {name}", format::target_number(index, lang))
}

fn destination_row<'a>(
    form: &RuleForm,
    filing: &Filing,
    lang: Language,
    palette: &Palette,
) -> Element<'a, Message> {
    page_kit::form_row(
        lang.text(Msg::SortingRuleTarget),
        destination_control(form, filing, lang, palette),
        None,
        palette,
    )
}

pub(in crate::ui) fn destination_control<'a>(
    form: &RuleForm,
    filing: &Filing,
    lang: Language,
    palette: &Palette,
) -> Element<'a, Message> {
    let items: Vec<MenuItem<Message>> = filing
        .targets
        .iter()
        .enumerate()
        .map(|(index, setting)| {
            MenuItem::new(
                target_label(index, setting, lang),
                send_form(RuleFormMessage::Destination(setting.target.id.clone())),
            )
        })
        .collect();
    let selected = filing
        .targets
        .iter()
        .position(|setting| setting.target.id == form.destination)
        .unwrap_or(0);
    page_kit::field_dropdown(TARGET_DROPDOWN_WIDTH, &items, selected, palette)
}

fn subfolder_row<'a>(
    form: &RuleForm,
    filing: &Filing,
    lang: Language,
    palette: &Palette,
) -> Element<'a, Message> {
    page_kit::form_row(
        lang.text(Msg::RulesFormSubfolder),
        subfolder_control(form, filing, lang, palette),
        Some(page_kit::hint(
            lang.text(Msg::RulesFormSubfolderHint),
            palette,
        )),
        palette,
    )
}

/// "Z1 › Versicherung/Kfz": the target and the folder below it a file goes to.
pub(in crate::ui) fn subfolder_shown(
    form: &RuleForm,
    filing: &Filing,
    lang: Language,
) -> Option<String> {
    let folder = form.subfolder_cleaned();
    if folder.is_empty() {
        return None;
    }
    let number = filing
        .targets
        .iter()
        .position(|setting| setting.target.id == form.destination)
        .map_or_else(String::new, |index| format::target_number(index, lang));
    Some(format!("{number} › {folder}"))
}

/// The folder below the target: typed as a relative path, or chosen in the system chooser that
/// starts in the target.
pub(in crate::ui) fn subfolder_control<'a>(
    form: &RuleForm,
    filing: &Filing,
    lang: Language,
    palette: &Palette,
) -> Element<'a, Message> {
    let field = page_kit::cell(vec![
        page_kit::text_field(
            lang.text(Msg::RulesFormSubfolderPlaceholder),
            &form.subfolder,
            SUBFOLDER_FIELD_ID,
            Some(|typed| send_form(RuleFormMessage::Subfolder(typed))),
            send_form(RuleFormMessage::Save),
            palette,
        ),
        kit::button(
            lang.text(Msg::RulesFormSubfolderChoose),
            Some(send_form(RuleFormMessage::ChooseSubfolder)),
            Tone::Secondary,
            palette,
        ),
    ]);
    // Always a column: if the field's place in the tree changed when the "Z1 › …" line comes
    // or goes, iced would drop the field's state and the typing would lose the focus.
    let mut lines = Column::new().push(field).spacing(GAP_XS);
    if let Some(shown) = subfolder_shown(form, filing, lang) {
        lines = lines.push(page_kit::value_dim(shown, palette));
    }
    lines.into()
}

fn pattern_row<'a>(form: &'a RuleForm, lang: Language, palette: &Palette) -> Element<'a, Message> {
    page_kit::form_row(
        lang.text(Msg::SortingRulePattern),
        pattern_control(form, send_form(RuleFormMessage::Save), lang, palette),
        None,
        palette,
    )
}

/// The pattern as a field with the block chips and the example it makes.
pub(in crate::ui) fn pattern_control<'a>(
    form: &'a RuleForm,
    on_submit: Message,
    lang: Language,
    palette: &Palette,
) -> Element<'a, Message> {
    let tokens: Vec<(String, Message)> = FILING_PLACEHOLDERS
        .iter()
        .map(|&name| {
            (
                format!("+{}", block_label(name, lang).unwrap_or(name)),
                send_form(RuleFormMessage::PatternChip(name)),
            )
        })
        .collect();
    let labelled: Vec<(&str, Message)> = tokens
        .iter()
        .map(|(label, message)| (label.as_str(), message.clone()))
        .collect();
    let problem = form
        .problems()
        .unknown_placeholder
        .map(|name| unknown_block_problem(form, &name, lang));
    let preview = if problem.is_none() {
        pattern_preview(form, lang)
    } else {
        None
    };
    kit::pattern_field(
        PatternField {
            value: &form.pattern,
            id: PATTERN_FIELD_ID,
            on_input: Box::new(|typed| send_form(RuleFormMessage::Pattern(typed))),
            on_submit,
            placeholder: lang.text(Msg::SortingPatternPlaceholder),
            tokens: &labelled,
            preview,
            problem,
            in_words: in_words(form, lang),
            focused_hint: focused_hint(form, lang),
            on_token_focus: Some(Box::new(|position| {
                send_form(RuleFormMessage::FocusBlock(
                    position.and_then(|at| FILING_PLACEHOLDERS.get(at).copied()),
                ))
            })),
        },
        palette,
    )
}

/// What the block under the pointer does; in the card that confirms a proposed rule the blocks
/// the pattern uses when no chip is pointed at.
fn focused_hint(form: &RuleForm, lang: Language) -> Option<String> {
    form.focused_block
        .and_then(|name| block_hint(name, lang))
        .or_else(|| {
            form.mail_proposal.as_ref()?;
            blocks_legend(&form.pattern, lang)
        })
}

/// The sentence that tells what the pattern makes, until the pattern has a block that
/// does not exist.
fn in_words(form: &RuleForm, lang: Language) -> Option<String> {
    if unknown_placeholder(&form.pattern).is_some() {
        return None;
    }
    let sentence = pattern_sentence(form.pattern.trim(), lang);
    (!sentence.is_empty()).then(|| {
        fill_template(
            lang.text(Msg::RulesFormReadsAs),
            &[("{sentence}", &sentence)],
        )
    })
}

/// A block of the pattern that does not exist: with the block it most likely meant, the
/// pattern as it would be and what that reads as.
fn unknown_block_problem(form: &RuleForm, unknown: &str, lang: Language) -> ErrorBlock<Message> {
    let block = chip_text(unknown);
    let Some(name) = closest_block(unknown) else {
        return ErrorBlock::plain(fill_template(
            lang.text(Msg::SortingPatternUnknownBlock),
            &[("{block}", &block)],
        ));
    };
    let label = block_label(name, lang).unwrap_or(name);
    let fixed = form.pattern.replacen(&block, &chip_text(name), 1);
    ErrorBlock {
        text: fill_template(
            lang.text(Msg::SortingPatternUnknownBlockGuess),
            &[("{block}", &block), ("{name}", label)],
        ),
        fixes: vec![(
            fill_template(lang.text(Msg::SortingPatternUseBlock), &[("{name}", label)]),
            send_form(RuleFormMessage::FixUnknownBlock(name)),
        )],
        preview: Some(fill_template(
            lang.text(Msg::SortingPatternUseBlockPreview),
            &[
                ("{pattern}", &fixed),
                ("{sentence}", &pattern_sentence(fixed.trim(), lang)),
            ],
        )),
        mark: None,
    }
}

#[cfg(test)]
// A failing assertion in a test is the signal, so `unwrap` belongs here; the
// lint is meant for the production paths.
mod tests {
    use super::*;
    use crate::rules_page::fixtures::page;
    use ncrs_index::TargetId;

    #[test]
    fn the_dialog_of_a_listed_rule_asks_before_it_removes_that_rule() {
        let mut rules = page();
        rules.begin_edit(1);
        let form = rules.form().unwrap();

        assert_eq!(
            remove_message(&rules, form),
            Some(RulesMessage::AskDelete(1))
        );

        rules.form_mut().unwrap().saving = true;
        let saving = rules.form().unwrap();
        assert_eq!(remove_message(&rules, saving), None);
    }

    #[test]
    fn the_result_of_a_mail_rule_is_the_first_file_of_its_dry_run() {
        use ncrs_filing::sorting::{MailTry, PlannedFile, TriedMail};
        let mut rules = page();
        rules.begin_new_in(TargetId::main());
        let mut form = rules.form().unwrap().clone();
        form.mail_try = Some(Ok(MailTry {
            mails: vec![TriedMail {
                subject: "Termin".to_owned(),
                sent_at: None,
                files: vec![PlannedFile {
                    file: "/home/Gesundheit/2026/2026-11-21_Rechnung.pdf".into(),
                    already_there: false,
                    target_name: "Gesundheit".to_owned(),
                    target_folder: "/home/Gesundheit".into(),
                }],
            }],
            ..MailTry::default()
        }));
        assert_eq!(
            real_result(&form).as_deref(),
            Some("2026/2026-11-21_Rechnung.pdf")
        );
    }

    #[test]
    fn the_dialog_of_a_new_rule_removes_nothing() {
        let mut rules = page();
        rules.begin_new_in(TargetId::main());
        let form = rules.form().unwrap();

        assert_eq!(remove_message(&rules, form), None);
    }
}

#[cfg(test)]
mod pattern_problem_tests {
    use super::*;

    #[test]
    fn a_mistyped_block_offers_the_real_one_and_says_what_it_would_make() {
        let mut form = RuleForm::new();
        form.pattern = "{year}/{absender}".to_owned();

        let block = unknown_block_problem(&form, "absender", Language::German);

        assert_eq!(block.text, "{absender} gibt es nicht. Meinst du Absender?");
        assert_eq!(block.fixes.len(), 1);
        assert_eq!(block.fixes[0].0, "Absender einsetzen");
        assert_eq!(
            block.preview.as_deref(),
            Some("wird zu „{year}/{sender}“. Ein Ordner je Jahr; der Dateiname aus Absender.")
        );
    }

    #[test]
    fn a_block_without_a_near_one_offers_nothing() {
        let form = RuleForm::new();

        let block = unknown_block_problem(&form, "zzzzzz", Language::German);

        assert!(block.fixes.is_empty());
    }
}
