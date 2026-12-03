//! The tags page of the settings: every tag in groups that fold, with the tick
//! that shows it in the file lists and the number of documents that have it.
//! Renaming and deleting an own tag ask in a small dialog. Pure view over
//! [`TagsPage`].

use iced::widget::{container, Column, Space};
use iced::{Element, Size};
use ncrs_config::file_list_tags::{FileListTags, TagGroup};
use ncrs_config::palette::Palette;
use ncrs_i18n::{fill_template, Language, Msg};
use ncrs_ui_kit::format;
use ncrs_ui_kit::frame::{DialogSize, Frame, KeyHints};
use ncrs_ui_kit::hermes_kit as page_kit;
use ncrs_ui_kit::kit::{self, Tone};
use ncrs_ui_kit::setting_rows::{switch, Group, RowButton, RowKey, SettingRow};
use ncrs_ui_kit::theme::spacing;

use crate::message::{Message, TagsMessage};
use crate::rules_page::rule_title;
use crate::tags_page::{TagRow, TagStep, TagsPage, TagsProblem};

pub const RENAME_ID: &str = "tags-rename";
pub const SEARCH_ID: &str = "tags-search";

const RENAME_WIDTH: f32 = 220.0;

fn send(message: TagsMessage) -> Message {
    Message::Tags(message)
}

/// The sections of the page: the switch for the file lists, the search and
/// the tags.
pub fn groups<'a>(
    state: &'a TagsPage,
    setting: &FileListTags,
    lang: Language,
    palette: &Palette,
) -> Vec<Group<'a, Message>> {
    let mut show = SettingRow::text(
        lang.text(Msg::SettingsRowFileTagsShow).to_owned(),
        Some(lang.text(Msg::TagsShowHint).to_owned()),
        switch(setting.show, Message::ToggleFileListTags, lang, palette),
    )
    .keyed(RowKey::Press(Message::ToggleFileListTags));
    show.problem = match state.problem() {
        Some(problem @ TagsProblem::Failed(_)) => Some(problem_text(problem, state, lang)),
        _ => None,
    };
    let search = SettingRow::text(
        lang.text(Msg::TagsSearchPlaceholder).to_owned(),
        None,
        page_kit::text_field(
            "",
            state.search(),
            SEARCH_ID,
            Some(|typed| send(TagsMessage::SearchChanged(typed))),
            send(TagsMessage::SearchChanged(state.search().to_owned())),
            palette,
        ),
    )
    .keyed(RowKey::Text(SEARCH_ID));
    let mut rows = vec![show, search];
    if !state.is_loaded() || !state.has_tags() {
        let note = if state.problem().is_some() {
            None
        } else if state.is_busy() {
            Some(Msg::TagsLoading)
        } else {
            Some(Msg::TagsEmpty)
        };
        if let Some(sentence) = note {
            rows.push(SettingRow::adding(
                Some(lang.text(sentence).to_owned()),
                None,
                Vec::new(),
            ));
        }
    } else {
        let tag_rows = state.rows();
        if tag_rows.is_empty() {
            rows.push(SettingRow::adding(
                Some(lang.text(Msg::TagsNoMatch).to_owned()),
                None,
                Vec::new(),
            ));
        }
        rows.extend(
            tag_rows
                .iter()
                .map(|tag_row| row_of(state, setting, tag_row, lang, palette)),
        );
    }
    vec![Group {
        intro: None,
        title: String::new(),
        rows,
    }]
}

fn row_of<'a>(
    state: &TagsPage,
    setting: &FileListTags,
    tag_row: &TagRow,
    lang: Language,
    palette: &Palette,
) -> SettingRow<'a, Message> {
    match tag_row {
        TagRow::Group(group) => SettingRow::folding_head(
            state.is_open(*group),
            Space::new().into(),
            lang.text(group_label(*group)).to_owned(),
            Some(group_count_text(*group, state.tag_count(*group), lang)),
            send(TagsMessage::ToggleOpen(*group)),
            vec![RowButton::check(
                state.group_check(setting, *group),
                Some(send(TagsMessage::ToggleGroup(*group))),
            )],
            palette,
        ),
        TagRow::Tag {
            group,
            tag,
            documents,
        } => {
            let mut actions = vec![RowButton::check(
                state.tag_check(setting, *group, tag),
                Some(send(TagsMessage::ToggleTag {
                    group: *group,
                    tag: tag.clone(),
                })),
            )];
            if *group == TagGroup::Own {
                actions.push(RowButton::new(
                    lang.text(Msg::TagsMenuRename),
                    Some(send(TagsMessage::StartRename(tag.clone()))),
                    Tone::Secondary,
                ));
                actions.push(RowButton::new(
                    lang.text(Msg::TagsMenuRemove),
                    Some(send(TagsMessage::AskDelete(tag.clone()))),
                    Tone::Secondary,
                ));
                if matches!(state.problem(), Some(TagsProblem::InUse { tag: held, .. }) if held == tag)
                {
                    actions.push(RowButton::new(
                        lang.text(Msg::TagsToRules),
                        Some(send(TagsMessage::ShowRules)),
                        Tone::Secondary,
                    ));
                }
            }
            let mut row = SettingRow::listed_buttons(
                state.label(*group, tag),
                None,
                Some(format::files_counted(*documents as usize, lang)),
                actions,
                palette,
            )
            .indented();
            if let Some(problem @ TagsProblem::InUse { tag: held, .. }) = state.problem() {
                if *group == TagGroup::Own && held == tag {
                    row.problem = Some(problem_text(problem, state, lang));
                }
            }
            row
        }
        TagRow::More { group, rest } => SettingRow::listed(
            fill_template(lang.text(Msg::TagsMore), &[("{count}", &rest.to_string())]),
            None,
            None,
            vec![kit::button(
                lang.text(Msg::TagsShowAll),
                Some(send(TagsMessage::Unfold(*group))),
                Tone::Secondary,
                palette,
            )],
            palette,
        )
        .keyed(RowKey::Press(send(TagsMessage::Unfold(*group)))),
    }
}

fn group_count_text(group: TagGroup, count: usize, lang: Language) -> String {
    let counted = if count == 1 {
        lang.text(Msg::TagsGroupCountOne).to_owned()
    } else {
        fill_template(
            lang.text(Msg::TagsGroupCountOther),
            &[("{count}", &format::grouped(count as u64, lang))],
        )
    };
    if group == TagGroup::Own {
        counted
    } else {
        format!("{counted} {}", lang.text(Msg::TagsGroupFixed))
    }
}

fn group_label(group: TagGroup) -> Msg {
    match group {
        TagGroup::Kind => Msg::SettingsFileTagsKind,
        TagGroup::Recipient => Msg::SettingsFileTagsRecipient,
        TagGroup::Sender => Msg::SettingsFileTagsSender,
        TagGroup::Year => Msg::SettingsFileTagsYear,
        TagGroup::Own => Msg::SettingsFileTagsOwn,
    }
}

fn problem_text(problem: &TagsProblem, state: &TagsPage, lang: Language) -> String {
    match problem {
        TagsProblem::InUse { tag, rules } => {
            let names: Vec<String> = rules
                .iter()
                .map(|spec| rule_title(spec, lang, &state.kinds().catalog))
                .collect();
            fill_template(
                lang.text(Msg::TagsInUse),
                &[("{tag}", tag.as_str()), ("{rules}", &names.join(", "))],
            )
        }
        TagsProblem::Failed(detail) => fill_template(
            lang.text(Msg::TagsProblemFailed),
            &[("{detail}", detail.as_str())],
        ),
    }
}

/// The dialog that is up: the new name of a tag, or the question before it
/// is deleted.
pub fn dialog<'a>(
    state: &'a TagsPage,
    window: Size,
    lang: Language,
    palette: &Palette,
) -> Option<Element<'a, Message>> {
    let (title, body, confirm_label, confirm, tone): (
        Msg,
        Element<'a, Message>,
        Msg,
        Message,
        Tone,
    ) = match state.step()? {
        TagStep::Rename { tag, text } => (
            Msg::TagsRenameTitle,
            Column::new()
                .push(
                    container(page_kit::text_field(
                        "",
                        text,
                        RENAME_ID,
                        Some(|typed| send(TagsMessage::RenameChanged(typed))),
                        send(TagsMessage::ConfirmRename),
                        palette,
                    ))
                    .width(RENAME_WIDTH),
                )
                .push(page_kit::hint(
                    fill_template(
                        lang.text(Msg::TagsRenameHint),
                        &[(
                            "{documents}",
                            &format::files_counted(
                                state.documents_of(TagGroup::Own, tag) as usize,
                                lang,
                            ),
                        )],
                    ),
                    palette,
                ))
                .spacing(spacing::LINE_GAP)
                .into(),
            Msg::RulesFormSave,
            send(TagsMessage::ConfirmRename),
            Tone::Primary,
        ),
        TagStep::ConfirmDelete(tag) => (
            Msg::TagsDeleteConfirm,
            kit::paragraph(
                fill_template(
                    lang.text(Msg::TagsDeleteQuestion),
                    &[
                        ("{tag}", tag),
                        (
                            "{count}",
                            &format::grouped(state.documents_of(TagGroup::Own, tag), lang),
                        ),
                    ],
                ),
                palette,
            ),
            Msg::TagsDeleteConfirm,
            send(TagsMessage::ConfirmDelete),
            Tone::Danger,
        ),
    };
    Some(
        Frame::new(
            lang.text(title),
            body,
            DialogSize::Small,
            window,
            lang,
            palette,
        )
        .buttons(vec![
            kit::button(
                lang.text(Msg::DialogCancel),
                Some(send(TagsMessage::CancelStep)),
                Tone::Secondary,
                palette,
            ),
            kit::button(lang.text(confirm_label), Some(confirm), tone, palette),
        ])
        .on_close(send(TagsMessage::CancelStep))
        .hints(KeyHints {
            enter: false,
            tab: false,
        })
        .into_element(),
    )
}
