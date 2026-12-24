//! The tags page of the settings: every tag in a table with fixed columns, in groups that fold:
//! the tag, how many files have it, the tick that shows it in the file lists and the buttons to
//! change it. A tag that rules ask for gets a box under its row that leads to those rules.
//! Renaming and deleting an own tag ask in a small dialog. Pure view over [`TagsPage`].

use iced::widget::{container, Column};
use iced::{Element, Size};
use ncrs_config::file_list_tags::{FileListTags, TagGroup};
use ncrs_config::palette::Palette;
use ncrs_filing::tags_work::spec_without_tag;
use ncrs_i18n::{fill_template, Language, Msg};
use ncrs_index::{KindCatalog, RuleId, RuleSpec};
use ncrs_ui_kit::confirm::{Confirm, ConfirmFocus};
use ncrs_ui_kit::format;
use ncrs_ui_kit::frame::{DialogSize, EnterKey, Frame};
use ncrs_ui_kit::hermes_kit as page_kit;
use ncrs_ui_kit::kit::{self, Tone};
use ncrs_ui_kit::page::list_page::{PageMessage, FILTER_ID};
use ncrs_ui_kit::setting_rows::{switch, BoxLink, RowButton, RowKey, SettingRow, TableCells};
use ncrs_ui_kit::theme::spacing;

use crate::message::{Message, TagsMessage};
use crate::page_list::{
    danger_entry, entry, heard, menu_of, Board, BoardLine, Item, Line, PageList, ENTER_KEY,
};
use crate::rules_page::{rule_sentence, rule_title};
use crate::tags_page::{starts_open, TagRow, TagStep, TagsPage, TagsProblem};
use crate::ui::question;

pub const RENAME_ID: &str = "tags-rename";

const RENAME_WIDTH: f32 = 220.0;
const ESCAPE_KEY: &str = "Esc";
/// A rule whose pattern files by year: the box explains the word "Year".
const YEAR_BLOCK: &str = "{year}";

fn send(message: TagsMessage) -> Message {
    Message::Tags(message)
}

/// The switch for the file lists, the filter and the table of the tags.
pub fn board<'a>(
    state: &TagsPage,
    list: &'a PageList,
    setting: &FileListTags,
    lang: Language,
    palette: &Palette,
) -> Board<'a> {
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
            list.filter(),
            FILTER_ID,
            Some(|typed| heard(PageMessage::Typed(typed))),
            heard(PageMessage::Submitted),
            palette,
        ),
    );
    let switch_line = BoardLine::row(Line::TagSwitch, 0)
        .enter(Some(Message::ToggleFileListTags))
        .space(Some(Message::ToggleFileListTags));
    let mut items = vec![Item::of(show, switch_line), Item::plain(search)];
    if !state.is_loaded() || !state.has_tags() {
        let note = if state.problem().is_some() {
            None
        } else if state.is_busy() {
            Some(Msg::TagsLoading)
        } else {
            Some(Msg::TagsEmpty)
        };
        if let Some(sentence) = note {
            items.push(Item::plain(SettingRow::adding(
                Some(lang.text(sentence).to_owned()),
                None,
                Vec::new(),
            )));
        }
    } else {
        items.push(Item::plain(SettingRow::table_head(
            [
                lang.text(Msg::TagsColumnName).to_owned(),
                lang.text(Msg::TagsColumnFiles).to_owned(),
                lang.text(Msg::TagsColumnShown).to_owned(),
                lang.text(Msg::TagsColumnChange).to_owned(),
            ],
            palette,
        )));
        let is_open = |group| {
            list.list()
                .is_open(&Line::TagGroup(group), starts_open(group))
        };
        let tag_rows = state.rows(list.filter(), is_open);
        if tag_rows.is_empty() {
            items.push(Item::plain(SettingRow::adding(
                Some(fill_template(
                    lang.text(Msg::TagsNoMatch),
                    &[("{filter}", list.filter().trim())],
                )),
                None,
                Vec::new(),
            )));
        }
        let is_open = |group| !list.filter().trim().is_empty() || is_open(group);
        for tag_row in &tag_rows {
            items.extend(items_of(state, setting, tag_row, is_open, lang, palette));
        }
    }
    let mut board = Board::default();
    board.push(None, String::new(), items);
    board
}

/// The row of the table, and under an own tag that rules ask for the box about them.
fn items_of<'a>(
    state: &TagsPage,
    setting: &FileListTags,
    tag_row: &TagRow,
    is_open: impl Fn(TagGroup) -> bool,
    lang: Language,
    palette: &Palette,
) -> Vec<Item<'a>> {
    let unless_busy = |message| (!state.is_busy()).then_some(message);
    match tag_row {
        TagRow::Group(group) => vec![Item::of(
            SettingRow::table_group_head(
                is_open(*group),
                (
                    lang.text(group_label(*group)).to_owned(),
                    group_example(*group).map(|words| lang.text(words).to_owned()),
                    group_count_text(state.tag_count(*group), lang),
                ),
                heard(PageMessage::Folded(Line::TagGroup(*group))),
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
            ),
            BoardLine::head(Line::TagGroup(*group), 0, is_open(*group)),
        )],
        TagRow::Tag {
            group,
            tag,
            documents,
        } => {
            let is_own = *group == TagGroup::Own;
            let change = if is_own {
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
            let toggle = send(TagsMessage::ToggleTag {
                group: *group,
                tag: tag.clone(),
            });
            let menu = if is_own {
                let rename = unless_busy(send(TagsMessage::StartRename(tag.clone())));
                let remove = unless_busy(send(TagsMessage::AskDelete(tag.clone())));
                vec![
                    vec![entry(Msg::TagsMenuRename, "", rename)],
                    vec![danger_entry(Msg::TagsMenuRemove, remove)],
                ]
            } else {
                Vec::new()
            };
            let line = BoardLine::row(Line::Tag(*group, tag.clone()), 1)
                .enter(unless_busy(toggle.clone()))
                .space(unless_busy(toggle.clone()))
                .menu(menu);
            let row = SettingRow::table_row(
                state.label(*group, tag),
                TableCells {
                    count: Some(format::files_counted(*documents as usize, lang)),
                    check: Some(RowButton::check(
                        state.tag_check(setting, *group, tag),
                        Some(toggle),
                    )),
                    change,
                    change_note: None,
                    on_right_press: None,
                },
                palette,
            );
            let mut items = vec![Item::of(row, line)];
            if let Some(TagsProblem::InUse { tag: held, rules }) = state.problem() {
                if is_own && held == tag {
                    items.push(in_use_box(
                        held,
                        rules,
                        &state.kinds().catalog,
                        lang,
                        palette,
                    ));
                }
            }
            items
        }
        TagRow::More { group, rest } => vec![Item::of(
            SettingRow::table_more(
                fill_template(lang.text(Msg::TagsMore), &[("{count}", &rest.to_string())]),
                lang.text(Msg::TagsShowAll).to_owned(),
                send(TagsMessage::Unfold(*group)),
                palette,
            ),
            BoardLine::row(Line::MoreTags(*group), 1)
                .enter(Some(send(TagsMessage::Unfold(*group)))),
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
) -> Item<'a> {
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
    let mut menu = menu_of(&buttons);
    for (item, key) in menu.iter_mut().flatten().zip([ENTER_KEY, "", ESCAPE_KEY]) {
        key.clone_into(&mut item.key);
    }
    let line = BoardLine::row(Line::TagInUse(tag.to_owned()), 1)
        .enter(Some(send(TagsMessage::OpenRules(tag.to_owned()))))
        .button(rules.len())
        .menu(menu);
    Item::of(
        SettingRow::problem_box(sentence, links, Some(hint), buttons, palette),
        line,
    )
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
    focus: ConfirmFocus,
    window: Size,
    lang: Language,
    palette: &Palette,
) -> Option<Element<'a, Message>> {
    let counted = |text: Msg, tag: &str| {
        let count = format::grouped(state.documents_of(TagGroup::Own, tag), lang);
        fill_template(lang.text(text), &[("{tag}", tag), ("{count}", &count)])
    };
    let asked = |title: Msg, body: String, yes: TagsMessage| {
        question::confirm(
            lang.text(title).to_owned(),
            body,
            (Msg::DialogCancel, send(TagsMessage::CancelStep)),
            (title, send(yes), Tone::Danger),
            (focus, window, lang),
        )
    };
    Some(match state.step()? {
        TagStep::Rename { tag, text } => rename_dialog(state, (tag, text), window, lang, palette),
        TagStep::ConfirmDelete(tag) => question::dialog(
            asked(
                Msg::TagsDeleteConfirm,
                counted(Msg::TagsDeleteQuestion, tag),
                TagsMessage::ConfirmDelete,
            ),
            palette,
        ),
        TagStep::ConfirmRelease(tag) => question::dialog(
            Confirm {
                list: Some(rules_before_and_after(state, tag, lang, palette)),
                size: DialogSize::Wide,
                ..asked(
                    Msg::TagsReleaseTitle,
                    counted(Msg::TagsReleaseQuestion, tag),
                    TagsMessage::ConfirmRelease,
                )
            },
            palette,
        ),
    })
}

fn rename_dialog<'a>(
    state: &TagsPage,
    (tag, text): (&str, &'a str),
    window: Size,
    lang: Language,
    palette: &Palette,
) -> Element<'a, Message> {
    let files = format::files_counted(state.documents_of(TagGroup::Own, tag) as usize, lang);
    let body = Column::new()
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
            fill_template(lang.text(Msg::TagsRenameHint), &[("{documents}", &files)]),
            palette,
        ))
        .spacing(spacing::LINE_GAP);
    Frame::new(
        lang.text(Msg::TagsRenameTitle),
        body,
        DialogSize::Small,
        window,
        lang,
        palette,
    )
    .ask(
        Msg::DialogCancel,
        send(TagsMessage::CancelStep),
        (
            lang.text(Msg::RulesFormSave),
            Some(send(TagsMessage::ConfirmRename)),
            Tone::Primary,
        ),
        EnterKey::None,
    )
    .into_element()
}

/// Each rule that asks for the tag, before and after.
fn rules_before_and_after<'a>(
    state: &TagsPage,
    tag: &str,
    lang: Language,
    palette: &Palette,
) -> Element<'a, Message> {
    let mut lines = Column::new().spacing(spacing::L);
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
