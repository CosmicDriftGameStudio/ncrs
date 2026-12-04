//! The tags page of the settings: every tag in a table with fixed columns, in groups that fold:
//! the tag, how many files have it, the tick that shows it in the file lists and the buttons to
//! change it. A tag that rules ask for gets a box under its row that leads to those rules.
//! Renaming and deleting an own tag ask in a small dialog. Pure view over [`TagsPage`].

use iced::widget::{container, Column};
use iced::{Element, Point, Size};
use ncrs_config::file_list_tags::{FileListTags, TagGroup};
use ncrs_config::palette::Palette;
use ncrs_filing::tags_work::spec_without_tag;
use ncrs_i18n::{fill_template, Language, Msg};
use ncrs_index::{KindCatalog, RuleId, RuleSpec};
use ncrs_ui_kit::format;
use ncrs_ui_kit::frame::{DialogSize, Frame, KeyHints};
use ncrs_ui_kit::hermes_kit as page_kit;
use ncrs_ui_kit::kit::{self, Tone};
use ncrs_ui_kit::popup_menu::{popup_layer, popup_menu, PopupEntry, RightPress};
use ncrs_ui_kit::setting_rows::{
    switch, BoxLink, Group, RowButton, RowKey, SettingRow, TableCells,
};
use ncrs_ui_kit::theme::spacing;

use crate::message::{Message, TagsMessage};
use crate::rules_page::{rule_sentence, rule_title};
use crate::tags_page::{RowMenuEntry, TagRow, TagStep, TagsPage, TagsProblem, ROW_MENU_ENTRIES};

pub const RENAME_ID: &str = "tags-rename";
pub const SEARCH_ID: &str = "tags-search";

const RENAME_WIDTH: f32 = 220.0;
const ENTER_KEY: &str = "\u{23ce}";
const ESCAPE_KEY: &str = "Esc";
/// A rule whose pattern files by year: the box explains the word "Year".
const YEAR_BLOCK: &str = "{year}";

fn send(message: TagsMessage) -> Message {
    Message::Tags(message)
}

/// The sections of the page: the switch for the file lists, the search and
/// the table of the tags.
pub fn groups<'a>(
    state: &'a TagsPage,
    setting: &FileListTags,
    lang: Language,
    palette: &Palette,
) -> Vec<Group<'a, Message>> {
    let mut show = SettingRow::table_switch(
        lang.text(Msg::SettingsRowFileTagsShow).to_owned(),
        Some(lang.text(Msg::TagsShowHint).to_owned()),
        switch(setting.show, Message::ToggleFileListTags, lang, palette),
    )
    .keyed(RowKey::Press(Message::ToggleFileListTags));
    show.problem = match state.problem() {
        Some(TagsProblem::Failed(detail)) => Some(fill_template(
            lang.text(Msg::TagsProblemFailed),
            &[("{detail}", detail.as_str())],
        )),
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
        rows.push(SettingRow::table_head(
            [
                lang.text(Msg::TagsColumnName).to_owned(),
                lang.text(Msg::TagsColumnFiles).to_owned(),
                lang.text(Msg::TagsColumnShown).to_owned(),
                lang.text(Msg::TagsColumnChange).to_owned(),
            ],
            palette,
        ));
        let tag_rows = state.rows();
        if tag_rows.is_empty() {
            rows.push(SettingRow::adding(
                Some(lang.text(Msg::TagsNoMatch).to_owned()),
                None,
                Vec::new(),
            ));
        }
        for tag_row in &tag_rows {
            rows.extend(rows_of(state, setting, tag_row, lang, palette));
        }
    }
    vec![Group {
        intro: None,
        title: String::new(),
        rows,
    }]
}

/// The row of the table, and under an own tag that rules ask for the box about them.
fn rows_of<'a>(
    state: &TagsPage,
    setting: &FileListTags,
    tag_row: &TagRow,
    lang: Language,
    palette: &Palette,
) -> Vec<SettingRow<'a, Message>> {
    match tag_row {
        TagRow::Group(group) => vec![SettingRow::table_group_head(
            state.is_open(*group),
            (
                lang.text(group_label(*group)).to_owned(),
                group_example(*group).map(|words| lang.text(words).to_owned()),
                group_count_text(state.tag_count(*group), lang),
            ),
            send(TagsMessage::ToggleOpen(*group)),
            TableCells {
                count: None,
                check: Some(RowButton::check(
                    state.group_check(setting, *group),
                    Some(send(TagsMessage::ToggleGroup(*group))),
                )),
                change: Vec::new(),
                on_right_press: None,
                change_note: (*group != TagGroup::Own)
                    .then(|| lang.text(Msg::TagsNamesByHermes).to_owned()),
            },
            palette,
        )],
        TagRow::Tag {
            group,
            tag,
            documents,
        } => {
            let change = if *group == TagGroup::Own {
                vec![
                    RowButton::new(
                        lang.text(Msg::TagsMenuRename),
                        Some(send(TagsMessage::StartRename(tag.clone()))),
                        Tone::Secondary,
                    ),
                    RowButton::new(
                        lang.text(Msg::TagsMenuRemove),
                        Some(send(TagsMessage::AskDelete(tag.clone()))),
                        Tone::Secondary,
                    ),
                ]
            } else {
                Vec::new()
            };
            let mut rows = vec![SettingRow::table_row(
                state.label(*group, tag),
                TableCells {
                    count: Some(format::files_counted(*documents as usize, lang)),
                    check: Some(RowButton::check(
                        state.tag_check(setting, *group, tag),
                        Some(send(TagsMessage::ToggleTag {
                            group: *group,
                            tag: tag.clone(),
                        })),
                    )),
                    change,
                    change_note: None,
                    on_right_press: (*group == TagGroup::Own)
                        .then(|| send(TagsMessage::OpenRowMenu(tag.clone()))),
                },
                palette,
            )];
            if let Some(TagsProblem::InUse { tag: held, rules }) = state.problem() {
                if *group == TagGroup::Own && held == tag {
                    rows.push(in_use_box(
                        held,
                        rules,
                        &state.kinds().catalog,
                        lang,
                        palette,
                    ));
                }
            }
            rows
        }
        TagRow::More { group, rest } => vec![SettingRow::table_more(
            fill_template(lang.text(Msg::TagsMore), &[("{count}", &rest.to_string())]),
            lang.text(Msg::TagsShowAll).to_owned(),
            send(TagsMessage::Unfold(*group)),
            palette,
        )],
    }
}

/// Why the tag stays, which rules ask for it, and the ways on.
fn in_use_box<'a>(
    tag: &str,
    rules: &[(RuleId, RuleSpec)],
    kinds: &KindCatalog,
    lang: Language,
    palette: &Palette,
) -> SettingRow<'a, Message> {
    let sentence = match rules {
        [_] => fill_template(lang.text(Msg::TagsInUseOne), &[("{tag}", tag)]),
        _ => fill_template(
            lang.text(Msg::TagsInUseOther),
            &[("{tag}", tag), ("{count}", &rules.len().to_string())],
        ),
    };
    let links = rules
        .iter()
        .map(|(id, spec)| BoxLink {
            name: rule_title(spec, lang, kinds),
            plain: rule_sentence(spec, lang, kinds),
            on_press: send(TagsMessage::OpenRule(*id)),
        })
        .collect();
    let mut hint = lang.text(Msg::TagsInUseLinkHint).to_owned();
    if rules
        .iter()
        .any(|(_, spec)| spec.filing_pattern.contains(YEAR_BLOCK))
    {
        hint = format!("{hint} {}", lang.text(Msg::TagsInUseYearHint));
    }
    let release = match rules.len() {
        1 => lang.text(Msg::TagsReleaseOne).to_owned(),
        2 => lang.text(Msg::TagsReleaseTwo).to_owned(),
        count => fill_template(
            lang.text(Msg::TagsReleaseMany),
            &[("{count}", &count.to_string())],
        ),
    };
    let buttons = vec![
        RowButton::new(
            lang.text(Msg::TagsOpenRules),
            Some(send(TagsMessage::OpenRules(tag.to_owned()))),
            Tone::Primary,
        )
        .with_key(ENTER_KEY),
        RowButton::new(
            release,
            Some(send(TagsMessage::AskRelease(tag.to_owned()))),
            Tone::Secondary,
        ),
        RowButton::new(
            lang.text(Msg::DialogClose),
            Some(send(TagsMessage::DismissProblem)),
            Tone::Secondary,
        )
        .with_key(ESCAPE_KEY),
    ];
    SettingRow::problem_box(sentence, links, Some(hint), buttons, palette)
}

fn group_count_text(count: usize, lang: Language) -> String {
    if count == 1 {
        lang.text(Msg::TagsGroupCountOne).to_owned()
    } else {
        fill_template(
            lang.text(Msg::TagsGroupCountOther),
            &[("{count}", &format::grouped(count as u64, lang))],
        )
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

/// What the tags of the group look like, for the groups where that is not clear from the title.
fn group_example(group: TagGroup) -> Option<Msg> {
    match group {
        TagGroup::Kind => Some(Msg::TagsExampleKind),
        TagGroup::Sender => Some(Msg::TagsExampleSender),
        TagGroup::Recipient => Some(Msg::TagsExampleRecipient),
        TagGroup::Own | TagGroup::Year => None,
    }
}

/// The dialog that is up: the new name of a tag, the question before it is
/// deleted, or the question before the rules change and it is deleted.
pub fn dialog<'a>(
    state: &'a TagsPage,
    window: Size,
    lang: Language,
    palette: &Palette,
) -> Option<Element<'a, Message>> {
    let (title, body, confirm_label, confirm, tone, size): (
        Msg,
        Element<'a, Message>,
        Msg,
        Message,
        Tone,
        DialogSize,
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
            DialogSize::Small,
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
            DialogSize::Small,
        ),
        TagStep::ConfirmRelease(tag) => (
            Msg::TagsReleaseTitle,
            release_question(state, tag, lang, palette),
            Msg::TagsReleaseTitle,
            send(TagsMessage::ConfirmRelease),
            Tone::Danger,
            DialogSize::Wide,
        ),
    };
    Some(
        Frame::new(lang.text(title), body, size, window, lang, palette)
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

/// Where the menu starts across the window: past the tag names, before the count column.
const ROW_MENU_LEFT_SHARE: f32 = 0.30;

/// The menu of the row of an own tag, a little above the middle of the window and left of the
/// count column, which stays readable: the page does not know where its row stands.
pub fn row_menu<'a>(
    state: &'a TagsPage,
    window: Size,
    lang: Language,
    palette: &Palette,
) -> Option<Element<'a, Message>> {
    let menu = state.row_menu()?;
    let entries = ROW_MENU_ENTRIES
        .iter()
        .enumerate()
        .map(|(at, entry)| PopupEntry {
            label: lang
                .text(match entry {
                    RowMenuEntry::Rename => Msg::TagsMenuRename,
                    RowMenuEntry::Remove => Msg::TagsMenuRemove,
                })
                .to_owned(),
            key: None,
            is_selected: at == menu.cursor,
            on_press: Some(send(TagsMessage::RowMenuPick(Some(at)))),
            on_hover: Some(send(TagsMessage::RowMenuHover(at))),
        })
        .collect();
    let origin = Point::new(window.width * ROW_MENU_LEFT_SHARE, window.height / 3.0);
    Some(popup_layer(
        popup_menu(entries, origin, palette),
        Some(send(TagsMessage::CloseRowMenu)),
        RightPress::Dismiss,
    ))
}

/// The question and, for each rule that asks for the tag, the rule before and after.
fn release_question<'a>(
    state: &'a TagsPage,
    tag: &str,
    lang: Language,
    palette: &Palette,
) -> Element<'a, Message> {
    let mut lines = Column::new()
        .push(kit::paragraph(
            fill_template(
                lang.text(Msg::TagsReleaseQuestion),
                &[
                    ("{tag}", tag),
                    (
                        "{count}",
                        &format::grouped(state.documents_of(TagGroup::Own, tag), lang),
                    ),
                ],
            ),
            palette,
        ))
        .spacing(spacing::L);
    let kinds = &state.kinds().catalog;
    if let Some(TagsProblem::InUse { rules, .. }) = state.problem() {
        for (_, spec) in rules {
            let changed = |label: Msg, shown: &RuleSpec| {
                format!(
                    "{}: {}",
                    lang.text(label),
                    rule_sentence(shown, lang, kinds)
                )
            };
            lines = lines.push(
                Column::new()
                    .push(ncrs_ui_kit::setting_rows::strong_text(
                        rule_title(spec, lang, kinds),
                        palette,
                    ))
                    .push(kit::dim(changed(Msg::TagsReleaseBefore, spec), palette))
                    .push(kit::paragraph(
                        changed(Msg::TagsReleaseAfter, &spec_without_tag(spec, tag)),
                        palette,
                    ))
                    .spacing(spacing::XS),
            );
        }
    }
    lines.into()
}
