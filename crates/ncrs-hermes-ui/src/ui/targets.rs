//! The group "Targets and their rules" of the page Einsortieren: a folding
//! head per target and, unfolded, the rules of the target in the order they
//! apply.

use std::path::Path;

use iced::widget::container;
use ncrs_config::config::{Filing, TargetSetting};
use ncrs_config::palette::Palette;
use ncrs_filing::rules_work::ListedRule;
use ncrs_filing::sorting::{TargetState, WaitReason};
use ncrs_i18n::{fill_template, Language, Msg};
use ncrs_index::{RuleMail, RuleStage, UNCHANGED_OKS_FOR_AUTOMATIC};
use ncrs_ui_kit::format::{shown_path, target_number};
use ncrs_ui_kit::hermes_kit as page_kit;
use ncrs_ui_kit::kit::{self, Check, Tone};
use ncrs_ui_kit::setting_rows::{Group, RowButton, RuleCells, RuleStageCell, SettingRow};

use crate::message::{Message, RulesMessage, SuggestMessage};
use crate::rules_page::{conditions_short, hits_text, rule_title, RulesPage};
use crate::source_dialog::MailAccountChoice;
use crate::target_dialog::{target_name, TargetsMessage};
use crate::ui::sources::mail_source_label;

fn send(message: TargetsMessage) -> Message {
    Message::Targets(message)
}

fn send_rule(message: RulesMessage) -> Message {
    Message::Rules(message)
}

pub fn group<'a>(
    rules: Option<&RulesPage>,
    (filing, accounts): (&Filing, &[MailAccountChoice]),
    home: &Path,
    lang: Language,
    palette: &Palette,
) -> Group<'a, Message> {
    let mut rows: Vec<SettingRow<'a, Message>> = Vec::new();
    for (index, setting) in filing.targets.iter().enumerate() {
        rows.extend(target_rows(
            index,
            setting,
            rules,
            (filing, accounts),
            home,
            lang,
            palette,
        ));
    }
    if rows.is_empty() {
        rows.push(SettingRow::text(
            lang.text(Msg::SortingTargetsEmpty).to_owned(),
            None,
            container("").into(),
        ));
    }
    let mut head_buttons = vec![RowButton::new(
        lang.text(Msg::SortingAddTarget),
        Some(send(TargetsMessage::Add)),
        Tone::Secondary,
    )];
    if !filing.mail_sources.is_empty() {
        head_buttons.push(RowButton::new(
            lang.text(Msg::MailSuggestOpen),
            Some(Message::Suggest(SuggestMessage::OpenMail)),
            Tone::Secondary,
        ));
    }
    Group::headed(
        lang.text(Msg::SortingTargetsTitle),
        Some(lang.text(Msg::SortingTargetsNote)),
        head_buttons,
        rows,
        palette,
    )
}

fn target_rows<'a>(
    index: usize,
    setting: &TargetSetting,
    rules: Option<&RulesPage>,
    (filing, accounts): (&Filing, &[MailAccountChoice]),
    home: &Path,
    lang: Language,
    palette: &Palette,
) -> Vec<SettingRow<'a, Message>> {
    let target = &setting.target;
    let in_target: Vec<(usize, &ListedRule)> = rules
        .map(|page| page.rows_of(&target.id).collect())
        .unwrap_or_default();
    let none_at_all = in_target.is_empty();
    let filtered = rules.is_some_and(|page| page.tag_filter().is_some());
    let own: Vec<(usize, &ListedRule)> = in_target
        .into_iter()
        .filter(|(_, row)| rules.is_none_or(|page| page.is_shown(row)))
        .collect();
    if filtered && own.is_empty() {
        return Vec::new();
    }
    let open = rules.is_some_and(|page| page.is_unfolded(&target.id));
    let loaded = rules.is_some_and(|page| !page.is_busy());
    let state = rules.and_then(|page| page.target_state(&target.id));
    let mut buttons = vec![
        RowButton::new(
            lang.text(Msg::SortingAddRule),
            rules.map(|_| send_rule(RulesMessage::NewIn(target.id.clone()))),
            Tone::Secondary,
        ),
        RowButton::new(
            lang.text(if none_at_all {
                Msg::SortingSuggestScheme
            } else {
                Msg::SortingSuggestRules
            }),
            Some(send(TargetsMessage::Suggest(target.id.clone()))),
            if none_at_all {
                Tone::Primary
            } else {
                Tone::Secondary
            },
        ),
    ];
    match state {
        Some(TargetState::Waiting(WaitReason::Unconfirmed)) => buttons.push(RowButton::new(
            lang.text(Msg::SortingConfirmTarget),
            Some(send(TargetsMessage::Confirm(index))),
            Tone::Primary,
        )),
        Some(TargetState::Waiting(
            WaitReason::Missing | WaitReason::NotMounted | WaitReason::NotAccessible,
        )) => buttons.push(RowButton::new(
            lang.text(Msg::SortingRepickFolder),
            Some(send(TargetsMessage::Change(index))),
            Tone::Secondary,
        )),
        _ => {}
    }
    buttons.push(RowButton::new(
        lang.text(Msg::SortingChange),
        Some(send(TargetsMessage::Change(index))),
        Tone::Secondary,
    ));
    buttons.push(RowButton::new(
        lang.text(Msg::SortingRemove),
        Some(send(TargetsMessage::AskRemove(index))),
        Tone::Secondary,
    ));
    let mut head = SettingRow::folding_head(
        open,
        kit::tooltip(
            page_kit::target_chip(index, &target_number(index, lang), palette),
            fill_template(
                lang.text(Msg::SortingTargetChipTip),
                &[("{number}", &(index + 1).to_string())],
            ),
            iced::widget::tooltip::Position::Bottom,
            palette,
        ),
        target_name(target),
        Some(head_description(
            setting,
            (filing, accounts),
            state,
            home,
            lang,
        )),
        send(TargetsMessage::ToggleFold(target.id.clone())),
        buttons,
        palette,
    );
    if loaded && none_at_all {
        head.warning = Some(lang.text(Msg::SortingNoScheme).to_owned());
    }
    let mut rows = vec![head];
    if !open {
        return rows;
    }
    let last = own.len().saturating_sub(1);
    let fed_by_mail = filing
        .mail_sources
        .iter()
        .any(|listed| listed.source.targets.contains(&target.id));
    let portions = rule_portions(&own, rules, lang);
    for (place, (at, listed)) in own.into_iter().enumerate() {
        let mail = rules
            .map(|page| page.mail_of(listed.rule.id))
            .filter(|mail| fed_by_mail || mail.move_to_folder.is_some());
        rows.push(rule_row(
            at,
            (place > 0 && !filtered, place < last && !filtered),
            listed,
            (rules, mail.as_ref()),
            portions,
            lang,
            palette,
        ));
    }
    rows
}

/// The line under a rule that works on mail: how far it is from running by
/// itself and where the mail goes afterwards.
pub(in crate::ui) fn mail_stage(
    mail: &RuleMail,
    lang: Language,
) -> (RuleStageCell, Option<String>) {
    let of = UNCHANGED_OKS_FOR_AUTOMATIC as usize;
    let stage = match mail.stage {
        RuleStage::Automatic => RuleStageCell {
            label: lang.text(Msg::RulesStageAutomatic).to_lowercase(),
            done: of,
            of,
            runs_by_itself: true,
        },
        RuleStage::WithOk => {
            let shown = mail.unchanged_oks.min(UNCHANGED_OKS_FOR_AUTOMATIC);
            let progress = fill_template(
                lang.text(Msg::RulesFormStageProgress),
                &[
                    ("{done}", &shown.to_string()),
                    ("{of}", &UNCHANGED_OKS_FOR_AUTOMATIC.to_string()),
                ],
            );
            RuleStageCell {
                label: format!("{} · {progress}", lang.text(Msg::ActivityPageStageWithOk)),
                done: shown as usize,
                of,
                runs_by_itself: false,
            }
        }
    };
    let moves_to = mail
        .move_to_folder
        .as_ref()
        .map(|folder| fill_template(lang.text(Msg::RulesMailMovesTo), &[("{folder}", folder)]));
    (stage, moves_to)
}

fn state_text(state: Option<TargetState>, lang: Language) -> Option<&'static str> {
    let Some(TargetState::Waiting(reason)) = state else {
        return None;
    };
    Some(lang.text(match reason {
        WaitReason::Missing => Msg::SortingStateFolderMissing,
        WaitReason::NotMounted => Msg::SortingStateDriveMissing,
        WaitReason::NotAccessible => Msg::SortingStateUnreadable,
        WaitReason::Unconfirmed => Msg::SortingStateUnconfirmed,
        WaitReason::Paused => Msg::SortingStatePaused,
    }))
}

/// "~/Documents · from Downloads, Scans · state" or "… · no source yet".
fn head_description(
    setting: &TargetSetting,
    (filing, accounts): (&Filing, &[MailAccountChoice]),
    state: Option<TargetState>,
    home: &Path,
    lang: Language,
) -> String {
    let target = &setting.target;
    let path = shown_path(&target.path, home);
    let sources: Vec<String> = filing
        .sources
        .iter()
        .filter(|source| source.source.targets.contains(&target.id))
        .map(|source| {
            source
                .source
                .path
                .file_name()
                .map_or_else(String::new, |last| last.to_string_lossy().into_owned())
        })
        .chain(
            filing
                .mail_sources
                .iter()
                .filter(|source| source.source.targets.contains(&target.id))
                .map(|source| mail_source_label(&source.source, accounts)),
        )
        .collect();
    let line = if sources.is_empty() {
        if filing.sources.is_empty() && filing.mail_sources.is_empty() {
            path.clone()
        } else {
            fill_template(lang.text(Msg::SortingTargetNoSource), &[("{path}", &path)])
        }
    } else {
        fill_template(
            lang.text(Msg::SortingTargetFrom),
            &[("{path}", &path), ("{sources}", &sources.join(", "))],
        )
    };
    match state_text(state, lang) {
        Some(waiting) => format!("{line} · {waiting}"),
        None => line,
    }
}

/// The shares of the condition and the pattern column for the rules of one target: by the longest
/// text of each, so a short pattern leaves room to the condition.
fn rule_portions(
    own: &[(usize, &ListedRule)],
    rules: Option<&RulesPage>,
    lang: Language,
) -> (u16, u16) {
    let longest = |text: &dyn Fn(&ListedRule) -> String| {
        own.iter()
            .map(|(_, listed)| text(listed).chars().count())
            .max()
            .unwrap_or_default()
            .clamp(MIN_PORTION, MAX_PORTION) as u16
    };
    let condition = longest(&|listed| {
        rules.map_or_else(String::new, |page| {
            conditions_short(&listed.rule.spec, lang, page.kinds())
        })
    });
    let pattern =
        longest(&|listed| ncrs_intake::pattern_in_words(&listed.rule.spec.filing_pattern, lang));
    (condition, pattern)
}

const MIN_PORTION: usize = 10;
const MAX_PORTION: usize = 40;

/// `at` is the place of the rule in the whole list; `(can_up, can_down)` is
/// whether it can move within its target.
fn rule_row<'a>(
    at: usize,
    (can_up, can_down): (bool, bool),
    listed: &ListedRule,
    (rules, mail): (Option<&RulesPage>, Option<&RuleMail>),
    portions: (u16, u16),
    lang: Language,
    palette: &Palette,
) -> SettingRow<'a, Message> {
    let spec = &listed.rule.spec;
    let idle = rules.is_some_and(|page| !page.is_busy());
    let (stage, note) = match mail.map(|shown| mail_stage(shown, lang)) {
        Some((stage, note)) => (Some(stage), note),
        None => (None, None),
    };
    let cells = RuleCells {
        name: rules.map_or_else(String::new, |page| rule_title(spec, lang, page.kinds())),
        stage,
        note,
        condition: rules.map_or_else(String::new, |page| {
            conditions_short(spec, lang, page.kinds())
        }),
        pattern: ncrs_intake::pattern_in_words(&spec.filing_pattern, lang),
        hits: if spec.enabled {
            hits_text(listed.hits, lang)
        } else {
            lang.text(Msg::RulesOff).to_owned()
        },
        portions,
    };
    SettingRow::listed_rule(
        RowButton::check(
            if spec.enabled { Check::On } else { Check::Off },
            idle.then(|| send_rule(RulesMessage::ToggleAt(at))),
        ),
        &cells,
        vec![
            RowButton::new(
                "↑",
                (idle && can_up).then(|| {
                    send_rule(RulesMessage::ReorderAt {
                        index: at,
                        delta: -1,
                    })
                }),
                Tone::Secondary,
            )
            .with_tip(lang.text(Msg::RulesMoveUp)),
            RowButton::new(
                "↓",
                (idle && can_down).then(|| {
                    send_rule(RulesMessage::ReorderAt {
                        index: at,
                        delta: 1,
                    })
                }),
                Tone::Secondary,
            )
            .with_tip(lang.text(Msg::RulesMoveDown)),
            RowButton::new(
                lang.text(Msg::SortingChange),
                idle.then(|| send_rule(RulesMessage::Edit(at))),
                Tone::Secondary,
            ),
        ],
        palette,
    )
}

#[cfg(test)]
// A failing assertion in a test is the signal, so `expect` belongs here; the
// lint is meant for the production paths.
mod tests {
    use std::path::PathBuf;

    use ncrs_index::TargetId;
    use ncrs_intake::SortTarget;
    use ncrs_ui_kit::setting_rows::{keyed_rows, RowKey};

    use super::*;
    use crate::rules_page::fixtures::page;

    #[test]
    fn a_rule_row_switches_moves_and_changes_the_rule_and_does_not_remove_it() {
        let rules = page();
        let filing = Filing {
            targets: vec![TargetSetting {
                target: SortTarget {
                    id: TargetId::main(),
                    name: "Documents".to_owned(),
                    path: PathBuf::from("/home/me/Documents"),
                    own_volume: None,
                },
                paused: None,
            }],
            ..Filing::default()
        };
        let keys = keyed_rows(
            vec![group(
                Some(&rules),
                (&filing, &[]),
                Path::new("/home/me"),
                Language::English,
                &Palette::default(),
            )],
            |_| true,
        );

        let middle = keys
            .iter()
            .find_map(|key| match key {
                RowKey::Buttons(presses)
                    if presses.contains(&send_rule(RulesMessage::ToggleAt(1))) =>
                {
                    Some(presses)
                }
                _ => None,
            })
            .expect("the second rule has a row");

        assert_eq!(
            middle,
            &[
                send_rule(RulesMessage::ToggleAt(1)),
                send_rule(RulesMessage::ReorderAt {
                    index: 1,
                    delta: -1
                }),
                send_rule(RulesMessage::ReorderAt { index: 1, delta: 1 }),
                send_rule(RulesMessage::Edit(1)),
            ]
        );
    }
}
