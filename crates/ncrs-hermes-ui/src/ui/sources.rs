//! The group of the sources on the page Einsortieren: the heading with the
//! button that adds one, and a row for each folder that is filed from.

use std::path::Path;

use iced::widget::{container, Row};
use iced::{alignment, Element};
use ncrs_config::config::{Filing, MailSourceSetting, PauseReason, SourceSetting};
use ncrs_config::palette::Palette;
use ncrs_i18n::{fill_template, Language, Msg};
use ncrs_index::TargetId;
use ncrs_intake::{LocationTransfer, MailSortSource, OnNoText};
use ncrs_ui_kit::activity_rows::{state_chip, ChipTone};
use ncrs_ui_kit::format::{self, shown_path};
use ncrs_ui_kit::hermes_kit::{self as page_kit, ChipKind, GAP_S, GAP_XS};
use ncrs_ui_kit::kit::{self, Tone};
use ncrs_ui_kit::setting_rows::{Group, RowButton, SettingRow};

use crate::message::Message;
use crate::sorting_page::{
    source_folder_name, SortingMessage, SortingPage, SourceFacts, SourceState,
};
use crate::source_dialog::MailAccountChoice;
use crate::target_dialog::target_name;

fn send(message: SortingMessage) -> Message {
    Message::Sorting(message)
}

pub fn group<'a>(
    page: &SortingPage,
    filing: &Filing,
    home: &Path,
    lang: Language,
    palette: &Palette,
) -> Group<'a, Message> {
    let mut rows: Vec<SettingRow<'a, Message>> = filing
        .sources
        .iter()
        .enumerate()
        .map(|(index, setting)| {
            let state = page.states.get(index).copied();
            source_row(index, setting, state, filing, home, lang, palette)
        })
        .collect();
    rows.extend(
        filing
            .mail_sources
            .iter()
            .enumerate()
            .map(|(index, setting)| mail_row(index, setting, page, filing, lang, palette)),
    );
    let no_source = rows.is_empty();
    if no_source {
        rows.push(SettingRow::text(
            lang.text(Msg::SortingSourcesEmpty).to_owned(),
            None,
            container("").into(),
        ));
    }
    Group::headed(
        lang.text(Msg::SortingSourcesTitle),
        None,
        vec![RowButton::new(
            lang.text(Msg::SortingAddSource),
            Some(send(SortingMessage::AddSource)),
            if no_source {
                Tone::Primary
            } else {
                Tone::Secondary
            },
        )],
        rows,
        palette,
    )
}

fn source_row<'a>(
    index: usize,
    setting: &SourceSetting,
    state: Option<SourceState>,
    filing: &Filing,
    home: &Path,
    lang: Language,
    palette: &Palette,
) -> SettingRow<'a, Message> {
    let source = &setting.source;
    let name = source_folder_name(&source.path);
    let status = state_text(state, source_summary(setting, lang), lang);
    let mut buttons = Vec::new();
    if let Some(SourceState::Ready {
        questions: questions @ 1..,
    }) = state
    {
        buttons.push(RowButton::new(
            questions_text(questions, lang),
            Some(send(SortingMessage::OpenQuestions(index))),
            Tone::Secondary,
        ));
    }
    if state.is_some_and(SourceState::folder_is_out_of_reach) {
        buttons.push(RowButton::new(
            lang.text(Msg::SortingRepickFolder),
            Some(send(SortingMessage::RepickSource(index))),
            Tone::Primary,
        ));
    }
    buttons.push(RowButton::new(
        lang.text(Msg::SortingChange),
        Some(send(SortingMessage::ChangeSource(index))),
        Tone::Secondary,
    ));
    buttons.push(RowButton::new(
        lang.text(Msg::SortingRemove),
        Some(send(SortingMessage::AskRemoveSource(index))),
        Tone::Secondary,
    ));
    SettingRow::listed_columns(
        name,
        Some(shown_path(&source.path, home)),
        |colors| route(&source.include, &source.targets, filing, lang, colors),
        Some(status),
        buttons,
        palette,
    )
}

/// "Work › Invoices": the name of the account, else its id, and the folder.
pub fn mail_source_label(source: &MailSortSource, accounts: &[MailAccountChoice]) -> String {
    let account = accounts
        .iter()
        .find(|listed| listed.id == source.account)
        .map_or(source.account.as_str(), |listed| listed.name.as_str());
    format!("{account} › {}", source.folder)
}

/// A mailbox that attachments are filed from: its folder as the name, the
/// account below it.
fn mail_row<'a>(
    index: usize,
    setting: &MailSourceSetting,
    page: &SortingPage,
    filing: &Filing,
    lang: Language,
    palette: &Palette,
) -> SettingRow<'a, Message> {
    let source = &setting.source;
    let status = match &setting.paused {
        Some(PauseReason::UnknownAccount(_)) => lang.text(Msg::SortingStateNoAccount).to_owned(),
        Some(PauseReason::InvalidGlob(_)) => lang.text(Msg::SortingStateGlobError).to_owned(),
        Some(_) => lang.text(Msg::SortingStatePaused).to_owned(),
        None => lang.text(Msg::SortingMailSummary).to_owned(),
    };
    let buttons = vec![
        RowButton::new(
            lang.text(Msg::SortingChange),
            Some(send(SortingMessage::ChangeMailSource(index))),
            Tone::Secondary,
        ),
        RowButton::new(
            lang.text(Msg::SortingRemove),
            Some(send(SortingMessage::RemoveMailSource(index))),
            Tone::Secondary,
        ),
    ];
    let account_name = page
        .accounts
        .iter()
        .find(|listed| listed.id == source.account)
        .map_or(source.account.as_str(), |listed| listed.name.as_str());
    let counts = page
        .facts
        .iter()
        .find(|facts| facts.account == source.account)
        .map(|facts| counts_text(facts, lang));
    SettingRow::listed_columns(
        mail_source_label(source, &page.accounts),
        None,
        move |colors| {
            let mut line = Row::new()
                .spacing(GAP_S)
                .align_y(alignment::Vertical::Center)
                .push(state_chip(account_name, ChipTone::Plain, colors));
            if let Some(shown) = &counts {
                line = line.push(kit::dim(shown.clone(), colors));
            }
            line.push(route(
                &source.include,
                &source.targets,
                filing,
                lang,
                colors,
            ))
            .into()
        },
        Some(status),
        buttons,
        palette,
    )
}

/// "2.876 Mails · ab 27.11.2024 · 14 neu".
fn counts_text(facts: &SourceFacts, lang: Language) -> String {
    let counts = fill_template(
        lang.text(Msg::SortingMailCounts),
        &[
            ("{count}", &format::grouped(facts.mails, lang)),
            ("{day}", facts.since_day.as_deref().unwrap_or("–")),
            ("{new}", &format::grouped(facts.new_mails, lang)),
        ],
    );
    match &facts.rejected_after {
        Some(time) => format!(
            "{} · {counts}",
            fill_template(lang.text(Msg::SortingMailRejected), &[("{time}", time)])
        ),
        None => counts,
    }
}

/// "[*.pdf] → [T1 Documents] [T2 Firm]".
fn route<'a>(
    include: &str,
    target_ids: &[TargetId],
    filing: &Filing,
    lang: Language,
    palette: &Palette,
) -> Element<'a, Message> {
    let mut line = Row::new()
        .spacing(GAP_S)
        .align_y(alignment::Vertical::Center);
    if !include.is_empty() {
        line = line.push(page_kit::chip(include, ChipKind::Automatic, None, palette));
    }
    let targets: Vec<Element<'a, Message>> = target_ids
        .iter()
        .filter_map(|id| {
            let at = filing
                .targets
                .iter()
                .position(|listed| listed.target.id == *id)?;
            let name = target_name(&filing.targets.get(at)?.target);
            let label = format!("{} {name}", format::target_number(at, lang));
            Some(page_kit::target_chip(at, &label, palette))
        })
        .collect();
    if !targets.is_empty() {
        line = line.push(kit::dim("→", palette)).extend(targets);
    }
    line.wrap().vertical_spacing(GAP_XS).into()
}

/// "move · without text: ask", the line of a source that works.
fn source_summary(setting: &SourceSetting, lang: Language) -> String {
    let source = &setting.source;
    let files = match source.transfer {
        LocationTransfer::Move => Msg::SortingSourceMove,
        LocationTransfer::Copy => Msg::SortingSourceCopy,
    };
    let when = if source.watch {
        Msg::SortingSourceWatched
    } else {
        Msg::SortingSourceOnce
    };
    let no_text = match source.no_text {
        OnNoText::Ask => Msg::SortingSourceNoTextAsk,
        OnNoText::Skip => Msg::SortingSourceNoTextSkip,
    };
    fill_template(
        lang.text(Msg::SortingSourceSummary),
        &[
            ("{when}", lang.text(when)),
            ("{files}", lang.text(files)),
            ("{no_text}", lang.text(no_text)),
        ],
    )
}

fn questions_text(questions: usize, lang: Language) -> String {
    if questions == 1 {
        return lang.text(Msg::SortingStateQuestionsOne).to_owned();
    }
    fill_template(
        lang.text(Msg::SortingStateQuestionsOther),
        &[("{count}", &questions.to_string())],
    )
}

fn state_text(state: Option<SourceState>, summary: String, lang: Language) -> String {
    match state {
        None | Some(SourceState::Ready { .. }) => summary,
        Some(SourceState::Paused) => lang.text(Msg::SortingStatePaused).to_owned(),
        Some(SourceState::DriveMissing) => lang.text(Msg::SortingStateDriveMissing).to_owned(),
        Some(SourceState::FolderMissing) => lang.text(Msg::SortingStateFolderMissing).to_owned(),
        Some(SourceState::Unreadable) => lang.text(Msg::SortingStateUnreadable).to_owned(),
        Some(SourceState::TargetWaiting) => lang.text(Msg::SortingStateTargetWaiting).to_owned(),
        Some(SourceState::GlobError) => lang.text(Msg::SortingStateGlobError).to_owned(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_rejected_password_comes_before_the_counts() {
        let facts = SourceFacts {
            account: "firma".to_owned(),
            mails: 640,
            since_day: Some("27.11.2024".to_owned()),
            new_mails: 3,
            rejected_after: Some("13:58".to_owned()),
        };
        assert_eq!(
            counts_text(&facts, Language::German),
            "Passwort abgelehnt · Stand 13:58 · 640 Mails · ab 27.11.2024 · 3 neu"
        );
    }
}
