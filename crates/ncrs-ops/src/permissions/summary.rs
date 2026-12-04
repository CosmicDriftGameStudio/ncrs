//! The words of the permissions dialog that say what Apply will do: the
//! summary box, the line under the count and what each choice does to the
//! files and folders inside.

use ncrs_i18n::{fill_template, Language, Msg};
use ncrs_ui_kit::format::{grouped, permission_string};
use ncrs_ui_kit::kit::Check;

use super::{Counting, PermissionTarget, PermissionsDialog, MASKS};

const EXECUTE_CELLS: [usize; 3] = [2, 5, 8];

/// What the summary box shows.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SummaryText {
    pub head: String,
    pub lines: Vec<String>,
    /// Entries of someone else that are skipped.
    pub foreign: Option<String>,
    /// Where they lie, behind the disclosure.
    pub places: Option<String>,
    pub irreversible: bool,
}

impl SummaryText {
    fn head_only(head: String) -> Self {
        Self {
            head,
            lines: Vec::new(),
            foreign: None,
            places: None,
            irreversible: false,
        }
    }
}

fn joined(parts: impl IntoIterator<Item = String>) -> String {
    parts.into_iter().collect::<Vec<_>>().join(" · ")
}

fn spelled(mode: u32) -> String {
    let mut text = permission_string(mode & 0o7777, '-');
    text.remove(0);
    let digits = if mode & 0o7000 != 0 {
        format!("{:04o}", mode & 0o7777)
    } else {
        format!("{:03o}", mode & 0o7777)
    };
    format!("{text} ({digits})")
}

fn name_of(target: &PermissionTarget) -> String {
    target
        .path
        .file_name()
        .map(|name| name.to_string_lossy().into_owned())
        .unwrap_or_default()
}

impl PermissionsDialog {
    /// The summary; `None` where there are no Unix rights to summarise.
    pub fn summary(&self, lang: Language) -> Option<SummaryText> {
        if self.windows {
            return None;
        }
        Some(if self.is_recursive() {
            self.recursive_summary(lang)
        } else {
            self.flat_summary(lang)
        })
    }

    fn background_part(&self, lang: Language) -> Option<String> {
        self.runs_in_background()
            .then(|| lang.text(Msg::PermissionsSummaryBackground).to_owned())
    }

    fn cell_name(&self, lang: Language, index: usize) -> String {
        const ROWS: [Msg; 3] = [
            Msg::PermissionsRowOwner,
            Msg::PermissionsRowGroup,
            Msg::PermissionsRowOthers,
        ];
        const RIGHTS: [Msg; 3] = [
            Msg::PermissionsRead,
            Msg::PermissionsWrite,
            Msg::PermissionsExecute,
        ];
        match (
            ROWS.get(index.div_euclid(3)),
            RIGHTS.get(index.rem_euclid(3)),
            index,
        ) {
            (Some(row), Some(right), 0..=8) => fill_template(
                lang.text(Msg::PermissionsSummaryWhat),
                &[("{who}", lang.text(*row)), ("{right}", lang.text(*right))],
            ),
            (_, _, super::SETUID) => lang.text(Msg::PermissionsSetuid).to_owned(),
            (_, _, super::SETGID) => lang.text(Msg::PermissionsSetgid).to_owned(),
            _ => lang.text(Msg::PermissionsSticky).to_owned(),
        }
    }

    /// "Others can no longer read": what one box of the grid does, in words.
    fn effect_sentence(&self, lang: Language, index: usize, on: bool) -> Option<String> {
        const WHO: [Msg; 3] = [
            Msg::PermissionsSummaryEffectOwner,
            Msg::PermissionsSummaryEffectGroup,
            Msg::PermissionsSummaryEffectOthers,
        ];
        const VERBS: [[Msg; 2]; 3] = [
            [
                Msg::PermissionsSummaryEffectReadOn,
                Msg::PermissionsSummaryEffectReadOff,
            ],
            [
                Msg::PermissionsSummaryEffectWriteOn,
                Msg::PermissionsSummaryEffectWriteOff,
            ],
            [
                Msg::PermissionsSummaryEffectExecuteOn,
                Msg::PermissionsSummaryEffectExecuteOff,
            ],
        ];
        let who = WHO.get(index.div_euclid(3))?;
        let verb = VERBS.get(index.rem_euclid(3))?.get(usize::from(!on))?;
        Some(format!("{} {}", lang.text(*who), lang.text(*verb)))
    }

    /// Changes to the entries themselves, from their modes.
    fn flat_summary(&self, lang: Language) -> SummaryText {
        let Some(plan) = self.plan() else {
            return SummaryText::head_only(lang.text(Msg::PermissionsSummaryUntouched).to_owned());
        };
        let (set, clear) = (plan.edit.set, plan.edit.clear);
        let after = |mode: u32| ((mode & !clear) | set) & 0o7777;
        let with_mode = || {
            self.targets
                .iter()
                .filter_map(|target| target.mode.map(|mode| (target, mode & 0o7777)))
        };
        let changed: Vec<(&PermissionTarget, u32)> = with_mode()
            .filter(|(_, mode)| after(*mode) != *mode)
            .collect();
        if changed.is_empty() {
            return SummaryText::head_only(lang.text(Msg::PermissionsSummaryNothing).to_owned());
        }
        let changed_cells: Vec<usize> = MASKS
            .iter()
            .enumerate()
            .filter(|(_, mask)| {
                changed
                    .iter()
                    .any(|(_, mode)| after(*mode) & **mask != mode & **mask)
            })
            .map(|(index, _)| index)
            .collect();
        let total = self.targets.len();
        let rights = match changed_cells.len() {
            1 => lang.text(Msg::PermissionsSummaryRightsOne).to_owned(),
            count => fill_template(
                lang.text(Msg::PermissionsSummaryRightsMany),
                &[("{count}", &count.to_string())],
            ),
        };
        let entries = self.entries_text(lang, changed.len(), total);
        let is_set = |index: usize| MASKS.get(index).is_some_and(|mask| set & mask != 0);
        let single_effect = match (total, changed_cells.as_slice()) {
            (1, [index]) => self.effect_sentence(lang, *index, is_set(*index)),
            _ => None,
        };
        let sentence = match &single_effect {
            Some(effect) => fill_template(
                lang.text(Msg::PermissionsSummaryHeadEffect),
                &[
                    ("{rights}", &rights),
                    ("{entries}", &entries),
                    ("{effect}", effect),
                ],
            ),
            None => fill_template(
                lang.text(Msg::PermissionsSummaryHead),
                &[("{rights}", &rights), ("{entries}", &entries)],
            ),
        };
        let head = joined(std::iter::once(sentence).chain(self.background_part(lang)));

        let lines = changed_cells
            .iter()
            .filter(|_| single_effect.is_none())
            .map(|index| {
                let on = is_set(*index);
                let template = match (total == 1, on) {
                    (true, true) => Msg::PermissionsSummaryCellOn,
                    (true, false) => Msg::PermissionsSummaryCellOff,
                    (false, true) => Msg::PermissionsSummaryCellAllOn,
                    (false, false) => Msg::PermissionsSummaryCellAllOff,
                };
                fill_template(
                    lang.text(template),
                    &[
                        ("{what}", &self.cell_name(lang, *index)),
                        ("{count}", &total.to_string()),
                    ],
                )
            })
            .collect();

        let mut notes = Vec::new();
        if let [(only_target, mode)] = changed.as_slice() {
            if total == 1 {
                notes.push(fill_template(
                    lang.text(Msg::PermissionsSummaryBeforeAfter),
                    &[
                        ("{before}", &spelled(*mode)),
                        ("{after}", &spelled(after(*mode))),
                    ],
                ));
            } else if changed_cells.len() == 1 {
                notes.push(fill_template(
                    lang.text(Msg::PermissionsSummaryOnlyFor),
                    &[
                        ("{name}", &name_of(only_target)),
                        ("{others}", &(total - 1).to_string()),
                    ],
                ));
            }
        }
        if self.has_mixed_box() {
            notes.push(lang.text(Msg::PermissionsSummaryDashesStay).to_owned());
        }
        let mut summary = SummaryText {
            head,
            lines,
            foreign: None,
            places: None,
            irreversible: false,
        };
        summary.lines.extend(notes);
        summary
    }

    /// "1 file", "5 files", "2 of 5 files".
    fn entries_text(&self, lang: Language, changed: usize, total: usize) -> String {
        if let [only] = self.targets.as_slice() {
            return lang
                .text(if only.is_dir {
                    Msg::PermissionsTitleFolderOne
                } else {
                    Msg::PermissionsTitleFileOne
                })
                .to_owned();
        }
        let unit = if self.all_folders() {
            Msg::PermissionsSummaryUnitFolders
        } else if self.has_folder() {
            Msg::PermissionsSummaryUnitEntries
        } else {
            Msg::PermissionsSummaryUnitFiles
        };
        if changed == total {
            fill_template(
                lang.text(Msg::PermissionsSummaryEntries),
                &[("{count}", &total.to_string()), ("{unit}", lang.text(unit))],
            )
        } else {
            fill_template(
                lang.text(Msg::PermissionsSummaryEntriesOf),
                &[
                    ("{changed}", &changed.to_string()),
                    ("{total}", &total.to_string()),
                    ("{unit}", lang.text(unit)),
                ],
            )
        }
    }

    /// The change goes into folders: what the count says.
    fn recursive_summary(&self, lang: Language) -> SummaryText {
        let background = self.background_part(lang);
        let Counting::Done(count) = &self.counting else {
            let head = joined(
                [
                    lang.text(Msg::PermissionsSummaryPendingHead).to_owned(),
                    lang.text(Msg::PermissionsSummaryPending).to_owned(),
                ]
                .into_iter()
                .chain(background),
            );
            return SummaryText {
                irreversible: true,
                ..SummaryText::head_only(head)
            };
        };
        let figure = |value: usize| grouped(value as u64, lang);
        let sentence = fill_template(
            lang.text(Msg::PermissionsSummaryRecursiveHead),
            &[
                ("{changed}", &figure(count.to_change())),
                ("{total}", &figure(count.entries)),
            ],
        );
        let fitting = match count.already_fitting {
            0 => None,
            1 => Some(lang.text(Msg::PermissionsSummaryFittingOne).to_owned()),
            many => Some(fill_template(
                lang.text(Msg::PermissionsSummaryFitting),
                &[("{count}", &figure(many))],
            )),
        };
        let head = joined(std::iter::once(sentence).chain(fitting).chain(background));
        let foreign = (count.foreign > 0).then(|| {
            let owner = match count.foreign_owners.as_slice() {
                [only] => only.clone(),
                _ => lang
                    .text(Msg::PermissionsSummaryForeignOtherOwners)
                    .to_owned(),
            };
            let template = if count.foreign == 1 {
                Msg::PermissionsSummaryForeignOne
            } else {
                Msg::PermissionsSummaryForeign
            };
            fill_template(
                lang.text(template),
                &[("{count}", &figure(count.foreign)), ("{owner}", &owner)],
            )
        });
        let places = (!count.foreign_places.is_empty()).then(|| {
            count
                .foreign_places
                .iter()
                .map(|(place, number)| format!("{place} ({number})"))
                .collect::<Vec<_>>()
                .join(", ")
        });
        SummaryText {
            head,
            lines: Vec::new(),
            foreign,
            places,
            irreversible: true,
        }
    }

    /// The line under the checkbox for the contents: how many entries lie
    /// inside, and that unclicked boxes stay.
    pub fn contents_line(&self, lang: Language) -> String {
        let counted = match &self.counting {
            Counting::Done(count) => {
                let figure = |value: usize| grouped(value as u64, lang);
                fill_template(
                    lang.text(Msg::PermissionsContentsCounted),
                    &[
                        ("{total}", &figure(count.below_folders + count.below_files)),
                        ("{folders}", &figure(count.below_folders)),
                        ("{files}", &figure(count.below_files)),
                    ],
                )
            }
            Counting::Running if self.count_seen > 0 => fill_template(
                lang.text(Msg::PermissionsContentsCountingSoFar),
                &[("{count}", &grouped(self.count_seen as u64, lang))],
            ),
            Counting::Idle | Counting::Running => {
                lang.text(Msg::PermissionsContentsCounting).to_owned()
            }
        };
        joined([counted, lang.text(Msg::PermissionsContentsNote).to_owned()])
    }

    fn execute_is(&self, wanted: Check, touched_only: bool) -> bool {
        EXECUTE_CELLS.iter().any(|index| {
            self.cells
                .get(*index)
                .is_some_and(|cell| cell.now == wanted && (cell.touched || !touched_only))
        })
    }

    /// What the choice for the files inside does, from the boxes.
    pub fn files_effect(&self, lang: Language) -> String {
        let message = match self.for_files {
            ncrs_fs::permissions::ForFiles::AsAbove if self.execute_is(Check::On, false) => {
                Msg::PermissionsEffectFilesChecksExec
            }
            ncrs_fs::permissions::ForFiles::AsAbove => Msg::PermissionsEffectFilesChecks,
            ncrs_fs::permissions::ForFiles::WithoutExecute => Msg::PermissionsEffectFilesNoExec,
            ncrs_fs::permissions::ForFiles::Unchanged => Msg::PermissionsEffectFilesUnchanged,
        };
        lang.text(message).to_owned()
    }

    /// What the choice for the folders inside does, and whether that is a
    /// warning: without Execute a folder cannot be opened.
    pub fn folders_effect(&self, lang: Language) -> (String, bool) {
        match self.for_folders {
            ncrs_fs::permissions::ForFolders::AsAbove if self.execute_is(Check::Off, true) => (
                lang.text(Msg::PermissionsEffectFoldersNoExec).to_owned(),
                true,
            ),
            ncrs_fs::permissions::ForFolders::AsAbove => (
                lang.text(Msg::PermissionsEffectFoldersChecks).to_owned(),
                false,
            ),
            ncrs_fs::permissions::ForFolders::Unchanged => (
                lang.text(Msg::PermissionsEffectFoldersUnchanged).to_owned(),
                false,
            ),
        }
    }

    /// The label of the Apply button.
    pub fn apply_label(&self, lang: Language) -> String {
        if !self.is_recursive() {
            return lang.text(Msg::PermissionsApply).to_owned();
        }
        match &self.counting {
            Counting::Done(count) => fill_template(
                lang.text(Msg::PermissionsApplyCount),
                &[("{count}", &grouped(count.to_change() as u64, lang))],
            ),
            Counting::Idle | Counting::Running => {
                lang.text(Msg::PermissionsApplyCounting).to_owned()
            }
        }
    }
}
