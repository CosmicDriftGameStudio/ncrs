//! The dialog in which one rule is made or changed, and the question before
//! one is removed. Pure view over [`RulesPage`].

use chrono::NaiveDate;
use iced::widget::{Column, Row};
use iced::{alignment, Element, Length, Size};
use ncrs_config::config::{Filing, TargetSetting};
use ncrs_config::palette::Palette;
use ncrs_filing::rules_work::{SortTryRow, SortTryState};
use ncrs_i18n::{fill_template, Language, Msg};
use ncrs_index::{ConditionKind, DocumentFields, Kinds, RuleStage, UNCHANGED_OKS_FOR_AUTOMATIC};
use ncrs_intake::{render_pattern_in, FILING_PLACEHOLDERS};
use ncrs_ui_kit::format;
use ncrs_ui_kit::frame::{DialogSize, Frame, KeyHints};
use ncrs_ui_kit::hermes_kit::{self as page_kit, ChipKind, MenuItem, RowTwo, GAP_S, GAP_XS};
use ncrs_ui_kit::kit::{self, PatternField, Tone};

use super::condition_editor::{
    add_condition_link, combinator_choice, condition_editor_rows, ConditionHost,
};
use super::mail_confirm;
use crate::message::{Message, RuleFormMessage, RulesMessage};
use crate::rule_form::{chip_text, RuleForm, RuleFormTarget, TryStatus};
use crate::rules_page::{conditions_text, rule_title, RulesPage};

/// Characters of a path of the try, so that it stays readable in the wide
/// dialog.
const TRY_PATH_CHARS: usize = 64;

/// Files of the try listed at once.
const TRY_VISIBLE_ROWS: usize = 8;

const TARGET_DROPDOWN_WIDTH: f32 = 320.0;

pub const NAME_FIELD_ID: &str = "rule-form-name";
pub const TAG_FIELD_ID: &str = "rule-form-tag";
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
    if let Some(detail) = state.problem() {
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
    for element in try_rows(form, filing, lang, palette) {
        body = body.push(element);
    }
    if state.edited_index().is_some() {
        body = body.push(kit::button(
            lang.text(Msg::SortingRemove),
            remove_message(state, form).map(send),
            Tone::Danger,
            palette,
        ));
    }
    Frame::new(
        lang.text(title),
        body,
        DialogSize::Wide,
        window,
        lang,
        palette,
    )
    .buttons(
        (!form.is_changed())
            .then(|| kit::dim(lang.text(Msg::RulesFormUnchanged), palette))
            .into_iter()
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
                    (form.is_changed() && !form.saving).then(|| send_form(RuleFormMessage::Save)),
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
            .then(|| lang.text(Msg::RulesFormProblemNoCondition).to_owned());
        let note = problem
            .or(missing)
            .map(|text| page_kit::error_line(text, palette));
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
    rows.push(pattern_row(form, lang, palette));
    rows.push(tags_row(form, lang, palette));
    rows.push(page_kit::section(
        lang.text(Msg::RulesFormMailSection),
        palette,
    ));
    rows.push(mail_move_row(form, lang, palette));
    rows.push(stage_row(form, lang, palette));
    rows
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

/// "Mail danach verschieben nach": the folder of the mail account; the mail is
/// never deleted.
fn mail_move_row<'a>(form: &RuleForm, lang: Language, palette: &Palette) -> Element<'a, Message> {
    page_kit::form_row(
        lang.text(Msg::RulesFormMailMoveTo),
        page_kit::text_field(
            lang.text(Msg::RulesFormMailMoveToPlaceholder),
            &form.mail_move_to,
            MAIL_MOVE_FIELD_ID,
            Some(|typed| send_form(RuleFormMessage::MailMoveTo(typed))),
            send_form(RuleFormMessage::Save),
            palette,
        ),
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
        RuleStage::Automatic => lang.text(Msg::RulesFormStageAutomaticNote).to_owned(),
    };
    page_kit::form_row(
        lang.text(Msg::RulesFormStage),
        kit::focusable_segmented(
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
        ),
        Some(page_kit::hint(note, palette)),
        palette,
    )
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

/// The files the rule as it stands in the form would sort, in the target it is
/// set to.
fn try_rows<'a>(
    form: &RuleForm,
    filing: &Filing,
    lang: Language,
    palette: &Palette,
) -> Vec<Element<'a, Message>> {
    let chip = filing
        .targets
        .iter()
        .position(|setting| setting.target.id == form.destination)
        .map(|index| format::target_number(index, lang));
    let mut rows: Vec<Element<'a, Message>> = vec![
        page_kit::section(lang.text(Msg::RulesTryHeading), palette),
        page_kit::hint(lang.text(Msg::RulesTryExplain), palette),
    ];
    match &form.live_try.status {
        TryStatus::Idle => {}
        TryStatus::Waiting | TryStatus::Running => {
            rows.push(page_kit::hint(lang.text(Msg::RulesTryLooking), palette));
        }
        TryStatus::Failed(detail) => rows.push(page_kit::error_line(
            fill_template(
                lang.text(Msg::RulesTryFailed),
                &[("{detail}", &format::ellipsize_end(detail, TRY_PATH_CHARS))],
            ),
            palette,
        )),
        TryStatus::Ready(tried) if tried.rows.is_empty() && tried.no_text == 0 => {
            if form.is_valid() {
                rows.push(page_kit::hint(lang.text(Msg::RulesTryEmpty), palette));
            }
        }
        TryStatus::Ready(tried) => {
            for row in tried.rows.iter().take(TRY_VISIBLE_ROWS) {
                rows.push(try_row(row, chip.clone(), lang, palette));
            }
            let hidden = tried
                .rows
                .len()
                .saturating_sub(TRY_VISIBLE_ROWS)
                .saturating_add(tried.more);
            if hidden > 0 {
                rows.push(page_kit::hint(
                    fill_template(
                        lang.text(Msg::RulesTryMore),
                        &[("{count}", &hidden.to_string())],
                    ),
                    palette,
                ));
            }
            if tried.no_text > 0 {
                rows.push(page_kit::hint(
                    fill_template(
                        lang.text(Msg::SortingTryNoText),
                        &[("{count}", &tried.no_text.to_string())],
                    ),
                    palette,
                ));
            }
        }
    }
    rows
}

fn try_row<'a>(
    row: &SortTryRow,
    chip: Option<String>,
    lang: Language,
    palette: &Palette,
) -> Element<'a, Message> {
    page_kit::list_row_two(
        RowTwo {
            primary: format::ellipsize_middle(&row.relative.display().to_string(), TRY_PATH_CHARS),
            secondary: try_state_text(&row.state, lang),
            right: chip,
            lead: None,
            muted: false,
        },
        false,
        None,
        palette,
    )
}

fn try_state_text(state: &SortTryState, lang: Language) -> String {
    match state {
        SortTryState::Filed(path) => format!(
            "→ {}",
            format::ellipsize_middle(&path.display().to_string(), TRY_PATH_CHARS)
        ),
        SortTryState::MissingValue(field) => fill_template(
            lang.text(Msg::SortingStateNoDate),
            &[("{block}", &chip_text(field.as_str()))],
        ),
        SortTryState::BadName => lang.text(Msg::SortingTryBadName).to_owned(),
        SortTryState::NameTaken(path) => fill_template(
            lang.text(Msg::SortingTryNameTaken),
            &[("{path}", &path.display().to_string())],
        ),
    }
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
    Some(below_target.display().to_string())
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
    let pattern = form.pattern.as_str();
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
                chip_text(name),
                send_form(RuleFormMessage::PatternChip(name)),
            )
        })
        .collect();
    let labelled: Vec<(&str, Message)> = tokens
        .iter()
        .map(|(label, message)| (label.as_str(), message.clone()))
        .collect();
    let problem = form.problems().unknown_placeholder.map(|name| {
        fill_template(
            lang.text(Msg::SortingPatternUnknownBlock),
            &[("{block}", &chip_text(&name))],
        )
    });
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
        },
        palette,
    )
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
