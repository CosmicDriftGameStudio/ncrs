//! Bottom bar: active path, selected entry info, or the last error.
use iced::widget::{button, column, container, row, text, tooltip, Space, Stack};
use iced::{alignment, Element, Length, Padding};

use ncrs_i18n::fill_template;
use ncrs_monitor::{StatusPart, BADGE_TRAIL_WIDTH};
use ncrs_ui_kit::badge_dot::badge_dot;
use ncrs_ui_kit::mini_history::mini_history;

use super::format;
use super::format::estimated_text_width;
use super::layout::STATUSBAR_HEIGHT;
use super::panel::PanelState;
use super::theme::{self, font_size, spacing};
use crate::fs::ReadError;
use crate::i18n::{Language, Msg};
use crate::messages::PanelSide;
use crate::palette::Palette;
use hermes_line::hermes_details;
pub use hermes_line::{HermesStatusLine, QuestionAnswer};

/// The path at the left of the bar: a text field, with a button that copies
/// the panel's path. The messages are the caller's, so
/// this stays a view.
pub struct PathBar<'a, M> {
    /// The text being edited; `None` shows the panel's own path.
    pub editing: Option<&'a str>,
    /// The home folder: the panel's path under it shows as `~/…`.
    pub home: &'a std::path::Path,
    pub on_input: fn(String) -> M,
    pub on_submit: M,
    pub on_copy: M,
    /// Set for a hit list: the bar then reads the search instead of a path
    /// and cannot be edited.
    pub hit_line: Option<HitLine>,
}

/// The line a hit list puts where the path stands, with the way back.
pub struct HitLine {
    pub text: String,
    pub back_key: String,
    pub back_label: String,
}

/// Room for the key and the words of the way back, next to the line.
const HIT_HINT_WIDTH: f32 = 150.0;
const HIT_LINE_MAX_WIDTH: f32 = 900.0;

/// Room left and right of each field of the bar.
const FIELD_PADDING_X: f32 = spacing::M;
/// The path field is as wide as its text, so the entry info stands right after
/// it; room for the copy button and for typing a longer path.
const PATH_EXTRA_WIDTH: f32 = 36.0;
const PATH_MIN_WIDTH: f32 = 160.0;
const PATH_MAX_WIDTH: f32 = 520.0;
const ENTRY_SEPARATOR: &str = " · ";
pub const PATH_FIELD_ID: &str = "statusbar-path";
const COPY_ICON_SIZE: f32 = 14.0;
const COPY_ICON_SQUARE: f32 = 9.0;

/// Two overlapping squares, drawn from widgets so no font or image is needed.
fn copy_icon<'a, M: 'a>(palette: &Palette) -> Element<'a, M> {
    let square = |filled: bool, offset: f32| {
        container(
            container(column![])
                .width(COPY_ICON_SQUARE)
                .height(COPY_ICON_SQUARE)
                .style(theme::icon_square(palette, filled)),
        )
        .padding(Padding {
            top: offset,
            left: offset,
            ..Padding::ZERO
        })
    };
    Stack::with_children([
        square(false, COPY_ICON_SIZE - COPY_ICON_SQUARE).into(),
        square(true, 0.0).into(),
    ])
    .width(COPY_ICON_SIZE)
    .height(COPY_ICON_SIZE)
    .into()
}

fn path_bar<'a, M: Clone + 'a>(
    panel: &'a PanelState,
    lang: Language,
    palette: &Palette,
    bar: PathBar<'a, M>,
) -> Element<'a, M> {
    if let Some(hit) = bar.hit_line {
        let cap = ncrs_ui_kit::kit::key_cap(&hit.back_key, palette);
        return row![
            text(hit.text)
                .size(font_size::FILE)
                .font(ncrs_ui_kit::APP_FONT)
                .wrapping(text::Wrapping::None),
            Space::new().width(Length::Fill),
            cap,
            text(hit.back_label)
                .size(font_size::SMALL)
                .color(palette.dim_text)
                .wrapping(text::Wrapping::None),
        ]
        .spacing(spacing::XS)
        .align_y(alignment::Vertical::Center)
        .into();
    }
    // Always a text field: a click puts the caret where it landed, and what it
    // shows is the panel's path until the user types something else.
    let shown = bar.editing.map_or_else(
        || ncrs_ui_kit::format::home_relative(&panel.path, bar.home),
        str::to_owned,
    );
    let path: Element<'a, M> = ncrs_ui_kit::kit::line_field(
        &shown,
        PATH_FIELD_ID,
        bar.on_input,
        Some(bar.on_submit),
        palette,
    );
    let copy = ncrs_ui_kit::kit::tooltip(
        button(copy_icon(palette))
            .on_press(bar.on_copy)
            .padding(3.0)
            .style(theme::icon_button(palette)),
        lang.text(Msg::StatusCopyPathTooltip),
        tooltip::Position::Top,
        palette,
    );
    row![container(path).width(Length::Fill).clip(true), copy]
        .spacing(spacing::CELL_PADDING_X / 2.0)
        .align_y(alignment::Vertical::Center)
        .into()
}

/// What a running job shows in the bar. Built by `App`, which owns the queue.
pub struct JobStatus {
    /// The name of what is running, already translated.
    pub label: &'static str,
    pub done: usize,
    pub total: usize,
    /// How far the job is, when that is finer than `done` of `total`: one
    /// large file is one item until its last byte.
    pub fraction: Option<f32>,
    /// How many jobs are waiting behind this one.
    pub waiting: usize,
    /// Whether the running job can be stopped. False while a prompt is open,
    /// where Escape means something else.
    pub abortable: bool,
    /// What the job is working on right now, after the counter.
    pub detail: Option<String>,
}

/// The filing progress at the right end of the bar; pressing it sends
/// `on_press`. The text is the caller's, already translated.
pub struct FilingBadge<M> {
    pub text: String,
    /// The text is in the error colour.
    pub failing: bool,
    pub on_press: M,
}

/// The dot after the version number while a newer release is known.
const UPDATE_DOT_SIZE: f32 = 7.0;

/// The app version at the very right of the bar; pressing it sends `on_press`.
pub struct VersionBadge<M> {
    pub text: String,
    pub on_press: M,
    /// The version of a newer release the update check found: a dot in the
    /// purple dot follows the number and the tooltip names it.
    pub update: Option<String>,
}

/// The short text of the System page at the far right of the bar; pressing it
/// opens the page.
pub struct MonitorBadge<M> {
    pub parts: Vec<StatusPart>,
    pub on_press: M,
}

fn warning_segment_of<'a, M: Clone + 'a>(
    badge: SpaceHintBadge<M>,
    palette: &Palette,
) -> Element<'a, M> {
    ncrs_ui_kit::page_status_bar::warning_segment(
        ncrs_ui_kit::page_status_bar::WarningSegment {
            text: badge.text,
            tooltip: Some(badge.tooltip),
            on_press: badge.on_press,
        },
        palette,
    )
}

/// The hint that the drive is nearly full; pressing it asks Hermes why.
pub struct SpaceHintBadge<M> {
    pub text: String,
    pub tooltip: String,
    pub on_press: M,
}

/// The hint of the App Store build in the last days of the trial and after it.
pub struct StoreBadge<M> {
    pub text: String,
    pub on_press: M,
    /// The trial is over: the hint is in the error color.
    pub expired: bool,
}

/// The branch of the repository the active panel is in, how far it is from its
/// upstream, and how many files changed.
pub struct GitLine {
    /// The branch, or the short commit when HEAD is detached.
    pub branch: String,
    pub ahead: u32,
    pub behind: u32,
    /// "5 changed", already in the language of the UI.
    pub changed: String,
}

fn git_line<'a, M: 'a>(line: GitLine, palette: &Palette) -> Element<'a, M> {
    let part = |content: String, color| {
        text(content)
            .size(font_size::SMALL)
            .color(color)
            .wrapping(text::Wrapping::None)
    };
    container(
        row![
            row![
                ncrs_ui_kit::file_icon::git_branch_icon(
                    palette.accent,
                    ncrs_ui_kit::git_mark::BRANCH_ICON_SIZE
                ),
                part(line.branch, palette.accent),
            ]
            .spacing(spacing::XS)
            .align_y(alignment::Vertical::Center),
            part(format!("\u{2191}{}", line.ahead), palette.success),
            part(
                format!("\u{2193}{}", line.behind),
                ncrs_ui_kit::git_mark::GitMark::Modified.color(palette),
            ),
            part(
                format!("{ENTRY_SEPARATOR}{}", line.changed),
                palette.dim_text
            ),
        ]
        .spacing(spacing::XS),
    )
    .padding([0.0, FIELD_PADDING_X])
    .into()
}

/// What goes on in the background, at the right of the bar.
pub struct Activity<'a, M> {
    /// The panel the bar speaks for: named in the mode field at its left end.
    pub side: PanelSide,
    /// The name of the colour theme, shown at the right end. `None` for a
    /// palette that is no preset.
    pub theme_name: Option<String>,
    pub job: Option<JobStatus>,
    /// What a press on the job text sends: the progress mask back. `None`
    /// where the job has no mask.
    pub job_press: Option<M>,
    pub filing: Option<FilingBadge<M>>,
    /// Makes the "access blocked" error a button. `None` where there is no
    /// settings page to open.
    pub on_blocked_press: Option<M>,
    /// Makes the failure text a button. `None` leaves it plain.
    pub on_failure_press: Option<M>,
    /// The press asks for a folder grant instead of opening the privacy
    /// settings, and the text says so.
    pub blocked_by_sandbox: bool,
    /// A confirmation that goes away by itself. It takes the right end of the
    /// bar from the filing progress and stands beside an error.
    pub notice: Option<&'a str>,
    /// What Hermes says about the file under the cursor: its state, why, and
    /// where it would go. Shown in place of the entry info.
    pub hermes_line: Option<HermesStatusLine<M>>,
    /// "Note: …": the first line of the note on the file under the cursor.
    pub note_line: Option<String>,
    /// The repository the active panel is in, at the right of the file info.
    pub git: Option<GitLine>,
    pub version: Option<VersionBadge<M>>,
    pub monitor: Option<MonitorBadge<M>>,
    pub store: Option<StoreBadge<M>>,
    pub space_hint: Option<SpaceHintBadge<M>>,
    /// "Space · 78 GB free of 926 GB", dim, while the drive is not above the warning level.
    pub space_free: Option<String>,
    /// Set while ncrs runs on a throwaway data folder (`--data-dir`): the
    /// bar says so at its right end.
    pub test_folder: Option<String>,
    /// How the date of the entry under the cursor is written.
    pub date_format: ncrs_core::DateFormat,
    /// The mail account that is out of reach, in the error colour at the right end,
    /// with the message a click on it sends.
    pub mail_trouble: Option<(String, M)>,
    /// The line of a panel that shows mail; it takes the place of the file's details.
    pub mail: Option<MailStatus<M>>,
    /// When the mail accounts were last read, for the right end of the bar over file panels.
    pub mail_sync: Option<String>,
}

/// The status bar over mail panels: where the list stands, the way to the activity page, and
/// when the accounts were last read.
pub struct MailStatus<M> {
    pub place: String,
    /// The link to the activity page; the mail form has none.
    pub activity: Option<String>,
    /// "heute 1 automatisch eingeordnet", between the place and the link.
    pub filed_today: Option<String>,
    /// "2 warten auf dich", between the filed count and the link.
    pub waiting: Option<String>,
    pub on_activity: M,
    /// Dim text at the right end, before the account that is out of reach.
    pub sync: Option<String>,
    /// What the last action did, with a tick, or why it failed, at the right end: the place
    /// stays on the left.
    pub outcome: Option<Result<String, String>>,
}

/// The tooltip of the version: the newer release when the update check
/// knows one, else what the number opens.
fn version_tooltip(newer: Option<&str>, lang: Language) -> String {
    match newer {
        Some(version) => fill_template(
            lang.text(Msg::StatusVersionUpdateTooltip),
            &[("{version}", version)],
        ),
        None => lang.text(Msg::StatusVersionTooltip).to_owned(),
    }
}

fn version_badge<'a, M: Clone + 'a>(
    badge: VersionBadge<M>,
    lang: Language,
    palette: &Palette,
) -> Element<'a, M> {
    let number = text(badge.text)
        .size(font_size::SMALL)
        .color(palette.dim_text)
        .wrapping(text::Wrapping::None);
    let tip = version_tooltip(badge.update.as_deref(), lang);
    let label: Element<'a, M> = if badge.update.is_some() {
        row![number, badge_dot(palette.border, UPDATE_DOT_SIZE)]
            .spacing(spacing::XS)
            .align_y(alignment::Vertical::Center)
            .into()
    } else {
        number.into()
    };
    ncrs_ui_kit::kit::tooltip(
        button(label)
            .on_press(badge.on_press)
            .padding([0.0, FIELD_PADDING_X])
            .style(theme::icon_button(palette)),
        tip,
        tooltip::Position::Top,
        palette,
    )
}

/// The width the path field takes: what it shows, within the limits of the bar.
fn path_width_of<M>(panel: &PanelState, path_bar_input: &PathBar<'_, M>) -> f32 {
    let path_chars = match (&path_bar_input.hit_line, path_bar_input.editing) {
        (Some(hit), _) => hit.text.chars().count(),
        (None, Some(typed)) => typed.chars().count(),
        (None, None) => ncrs_ui_kit::format::home_relative(&panel.path, path_bar_input.home)
            .chars()
            .count(),
    };
    if path_bar_input.hit_line.is_some() {
        (estimated_text_width(path_chars, font_size::FILE) + HIT_HINT_WIDTH).min(HIT_LINE_MAX_WIDTH)
    } else {
        (estimated_text_width(path_chars, font_size::FILE) + PATH_EXTRA_WIDTH)
            .clamp(PATH_MIN_WIDTH, PATH_MAX_WIDTH)
    }
}

/// The last failure in the error colour, a button when it can be opened.
fn failure_details<'a, M: Clone + 'a>(
    last_failure: &'a str,
    on_press: Option<M>,
    palette: &Palette,
) -> Element<'a, M> {
    let line = text(last_failure)
        .size(font_size::SMALL)
        .color(palette.error)
        .wrapping(text::Wrapping::None);
    match on_press {
        Some(press) => button(line)
            .padding(0)
            .style(theme::icon_button(palette))
            .on_press(press)
            .into(),
        None => line.into(),
    }
}

/// The read error of the panel; a blocked folder opens the settings.
fn read_error_details<'a, M: Clone + 'a>(
    error: &ReadError,
    shown: String,
    on_blocked_press: Option<M>,
    palette: &Palette,
) -> Element<'a, M> {
    let line = text(shown)
        .size(font_size::SMALL)
        .color(palette.error)
        .wrapping(text::Wrapping::None);
    match (error, on_blocked_press) {
        (ReadError::AccessBlocked { .. }, Some(open_settings)) => button(line)
            .padding(0)
            .style(theme::icon_button(palette))
            .on_press(open_settings)
            .into(),
        _ => line.into(),
    }
}

/// The bottom bar: path, then the running job, then the failure of the last
/// job, the panel's read error, or the selected entry; at the right the
/// notice or the filing progress.
///
/// A running job takes the middle: the file under the cursor is not what the
/// user is looking at while fifty thousand files are on their way.
pub fn view<'a, M: Clone + 'a>(
    panel: &'a PanelState,
    lang: Language,
    palette: &Palette,
    activity: Activity<'a, M>,
    failure: Option<&'a str>,
    search_file: Option<String>,
    path_bar_input: PathBar<'a, M>,
) -> Element<'a, M> {
    let Activity {
        side,
        theme_name,
        job,
        job_press,
        filing,
        on_blocked_press,
        on_failure_press,
        blocked_by_sandbox,
        notice,
        hermes_line,
        note_line,
        git,
        version,
        monitor,
        store,
        space_hint,
        space_free,
        test_folder,
        date_format,
        mail_trouble,
        mail,
        mail_sync: file_panels_sync,
    } = activity;
    let (mail_line, mail_sync, mail_outcome) = mail_line_and_sync(mail, file_panels_sync);
    // Over a mail list the place of the list stands where the folder path would.
    let over_mail = mail_line.is_some();
    // The search line names its own root, so the panel's folder would say something else beside it.
    let over_search = !over_mail && search_file.as_deref().is_some_and(|file| !file.is_empty());
    let path_width = if over_mail || over_search {
        0.0
    } else {
        path_width_of(panel, &path_bar_input)
    };
    let path = if over_mail || over_search {
        Space::new().into()
    } else {
        path_bar(panel, lang, palette, path_bar_input)
    };

    let details: Element<'a, M> = if let Some(last_failure) = failure {
        failure_details(last_failure, on_failure_press, palette)
    } else if let Some(error) = &panel.error {
        let shown = format_error(error, &panel.path, lang, blocked_by_sandbox);
        read_error_details(error, shown, on_blocked_press, palette)
    } else if let Some((place, filed_today, waiting, mail_activity, on_activity)) = mail_line {
        mail_place_line(
            place,
            filed_today,
            waiting,
            mail_activity,
            on_activity,
            palette,
        )
    } else if let Some(file) = search_file {
        text(file)
            .size(font_size::SMALL)
            .wrapping(text::Wrapping::None)
            .into()
    } else if let (Some(line), Some(entry)) = (hermes_line, panel.selected_entry()) {
        hermes_details(&entry.name.to_string_lossy(), line, palette)
    } else if let Some(entry) = panel.selected_entry() {
        entry_info(entry, note_line, date_format, lang, palette)
    } else {
        text(if panel.loading {
            lang.text(Msg::StatusLoading)
        } else {
            ""
        })
        .size(font_size::SMALL)
        .color(palette.dim_text)
        .into()
    };

    /// The job line: what it is, how far along, and the abort hint. Returns
    /// None when nothing is running, so the bar falls back to the file info.
    fn job_text<'a, M: Clone + 'a>(
        job: &JobStatus,
        lang: Language,
        palette: &Palette,
    ) -> Element<'a, M> {
        const SEPARATOR: &str = "  •  ";
        const JOB_BAR_WIDTH: f32 = 80.0;
        let progress_values = [
            (
                "{done}",
                format::grouped(u64::try_from(job.done).unwrap_or_default(), lang),
            ),
            (
                "{total}",
                format::grouped(u64::try_from(job.total).unwrap_or_default(), lang),
            ),
        ];
        let progress: Vec<(&str, &str)> = progress_values
            .iter()
            .map(|(name, value)| (*name, value.as_str()))
            .collect();

        // A label that carries its own counter, like the permissions one, is the whole line.
        let mut line = if job.label.contains("{done}") {
            fill_template(job.label, &progress)
        } else {
            let counter = fill_template(lang.text(Msg::JobProgress), &progress);
            format!("{}  {counter}", job.label)
        };
        if let Some(detail) = &job.detail {
            line.push_str(" · ");
            line.push_str(detail);
        }
        if job.waiting > 0 {
            let waiting = fill_template(
                lang.text(Msg::JobQueued),
                &[("{count}", &job.waiting.to_string())],
            );
            line.push_str(SEPARATOR);
            line.push_str(&waiting);
        }
        if job.abortable {
            line.push_str(SEPARATOR);
            line.push_str(lang.text(Msg::JobAbort));
        }
        let words = text(line)
            .size(font_size::SMALL)
            .color(palette.text)
            .wrapping(text::Wrapping::None);
        if job.total == 0 {
            return words.into();
        }
        let fraction = job.fraction.unwrap_or(job.done as f32 / job.total as f32);
        row![
            words,
            container(ncrs_ui_kit::kit::progress_bar(fraction, palette)).width(JOB_BAR_WIDTH),
        ]
        .spacing(spacing::M)
        .align_y(alignment::Vertical::Center)
        .into()
    }

    // A running job replaces the file info, not the path: the path is where the
    // operation is going, which is still what the user is watching.
    let middle: Element<'a, M> = match &job {
        Some(running) => match job_press {
            Some(press) => button(job_text(running, lang, palette))
                .padding(0)
                .style(theme::icon_button(palette))
                .on_press(press)
                .into(),
            None => job_text(running, lang, palette),
        },
        None => details,
    };
    let mode = lang.text(match side {
        PanelSide::Left => Msg::StatusModeLeft,
        PanelSide::Right => Msg::StatusModeRight,
    });
    let mode_field = container(
        text(mode)
            .size(font_size::SMALL)
            .wrapping(text::Wrapping::None),
    )
    .padding([0.0, FIELD_PADDING_X])
    .height(Length::Fill)
    .align_y(alignment::Vertical::Center)
    .style(theme::mode_field(palette));

    let mut bar = row![
        mode_field,
        container(path)
            .width(path_width)
            .padding([
                0.0,
                if over_mail || over_search {
                    0.0
                } else {
                    FIELD_PADDING_X
                }
            ])
            .clip(true),
        container(middle)
            .width(Length::Fill)
            .padding([0.0, FIELD_PADDING_X])
            .clip(true),
    ]
    .align_y(alignment::Vertical::Center);
    if let Some(line) = git {
        bar = bar.push(git_line(line, palette));
    }
    if let Some(shown) = notice {
        bar = bar.push(
            text(format!("\u{2713} {shown}"))
                .size(font_size::SMALL)
                .color(palette.success)
                .wrapping(text::Wrapping::None),
        );
    } else if let Some(badge) = filing {
        bar = bar.push(
            button(
                text(badge.text)
                    .size(font_size::SMALL)
                    .color(if badge.failing {
                        palette.error
                    } else {
                        palette.text
                    })
                    .wrapping(text::Wrapping::None),
            )
            .on_press(badge.on_press)
            .padding([0.0, spacing::XS])
            .style(theme::icon_button(palette)),
        );
    }
    let general_notes = if over_mail {
        [None, None, None]
    } else {
        [
            test_folder,
            Some(lang.base().code().to_uppercase()),
            theme_name,
        ]
    };
    for dim in general_notes.into_iter().flatten() {
        bar = bar.push(
            container(
                text(dim)
                    .size(font_size::SMALL)
                    .color(palette.dim_text)
                    .wrapping(text::Wrapping::None),
            )
            .padding([0.0, FIELD_PADDING_X]),
        );
    }
    if let Some(badge) = space_hint {
        bar = bar.push(warning_segment_of(badge, palette));
    } else if let Some(quiet) = space_free {
        bar = bar.push(
            container(
                text(quiet)
                    .size(font_size::SMALL)
                    .color(palette.dim_text)
                    .wrapping(text::Wrapping::None),
            )
            .padding([0.0, FIELD_PADDING_X]),
        );
    }
    if let Some(badge) = store {
        bar = bar.push(store_badge(badge, palette));
    }
    if let Some(badge) = version.filter(|_| !over_mail) {
        bar = bar.push(version_badge(badge, lang, palette));
    }
    if let Some(badge) = monitor {
        bar = bar.push(monitor_badge(badge, lang, palette));
    }

    let trouble_follows = mail_trouble.is_some();
    let sync_leads = mail_sync.is_some();
    bar = bar.extend(mail_outcome.map(|outcome| {
        let (line, color) = match outcome {
            Ok(done) => (format!("\u{2713} {done}"), palette.success),
            Err(reason) => (reason, palette.error),
        };
        mail_sync_note(line, trouble_follows || sync_leads, color)
    }));
    bar = bar.extend(mail_sync.map(|line| mail_sync_note(line, trouble_follows, palette.dim_text)));
    bar = bar.extend(
        mail_trouble.map(|(trouble, press)| mail_trouble_note(trouble, press, sync_leads, palette)),
    );

    container(column![
        theme::horizontal_rule(palette.border_inactive),
        container(bar).width(Length::Fill).height(Length::Fill),
    ])
    .height(STATUSBAR_HEIGHT)
    .width(Length::Fill)
    .style(theme::statusbar(palette))
    .into()
}

/// The mail sync line of the bar; a trouble note after it takes the separator.
fn mail_sync_note<'a, M: 'a>(
    line: String,
    trouble_follows: bool,
    color: iced::Color,
) -> Element<'a, M> {
    let shown = if trouble_follows {
        format!("{line} {ENTRY_SEPARATOR}")
    } else {
        line
    };
    container(
        text(shown)
            .size(font_size::SMALL)
            .color(color)
            .wrapping(text::Wrapping::None),
    )
    .padding(if trouble_follows {
        iced::Padding::new(0.0).left(FIELD_PADDING_X)
    } else {
        iced::Padding::from([0.0, FIELD_PADDING_X])
    })
    .into()
}

/// The store badge: red once the trial or licence ran out.
fn store_badge<'a, M: Clone + 'a>(badge: StoreBadge<M>, palette: &Palette) -> Element<'a, M> {
    button(
        text(badge.text)
            .size(font_size::SMALL)
            .color(if badge.expired {
                palette.error
            } else {
                palette.text
            })
            .wrapping(text::Wrapping::None),
    )
    .on_press(badge.on_press)
    .padding([0.0, FIELD_PADDING_X])
    .style(theme::icon_button(palette))
    .into()
}

fn badge_values<'a, M: 'a>(parts: Vec<StatusPart>, palette: &Palette) -> Element<'a, M> {
    row(parts.into_iter().map(|part| {
        let name = text(part.text)
            .size(font_size::SMALL)
            .color(palette.dim_text)
            .wrapping(text::Wrapping::None);
        match part.trail {
            Some(trail) => row![
                name,
                container(mini_history(&trail, 100.0, false, palette)).width(BADGE_TRAIL_WIDTH),
            ]
            .spacing(spacing::XS)
            .align_y(alignment::Vertical::Center)
            .into(),
            None => name.into(),
        }
    }))
    .spacing(spacing::M)
    .align_y(alignment::Vertical::Center)
    .into()
}

/// The system monitor badge, with its tooltip.
fn monitor_badge<'a, M: Clone + 'a>(
    badge: MonitorBadge<M>,
    lang: Language,
    palette: &Palette,
) -> Element<'a, M> {
    ncrs_ui_kit::kit::tooltip(
        button(badge_values(badge.parts, palette))
            .on_press(badge.on_press)
            .padding([0.0, FIELD_PADDING_X])
            .style(theme::icon_button(palette)),
        lang.text(Msg::MonitorBadgeTooltip),
        tooltip::Position::Top,
        palette,
    )
}

/// Name, size and date of the entry under the cursor; the note of the job after them.
fn entry_info<'a, M: 'a>(
    entry: &ncrs_core::FileEntry,
    note_line: Option<String>,
    date_format: ncrs_core::DateFormat,
    lang: Language,
    palette: &Palette,
) -> Element<'a, M> {
    let name = entry.name.to_string_lossy().into_owned();
    let dim = |content: String| {
        text(content)
            .size(font_size::SMALL)
            .color(palette.dim_text)
            .wrapping(text::Wrapping::None)
    };
    let mut info = row![
        dim(name).font(ncrs_ui_kit::APP_FONT),
        dim(ENTRY_SEPARATOR.to_owned()),
        dim(format::entry_size_in(
            entry,
            ncrs_core::SizeFormat::Readable,
            lang,
        )),
    ];
    // The parent entry has no date; no dangling separator then.
    let modified = format::time_in(entry.modified, date_format, lang);
    if !modified.is_empty() {
        info = info
            .push(dim(ENTRY_SEPARATOR.to_owned()))
            .push(dim(modified));
    }
    if let Some(note) = note_line {
        info = info.push(dim(ENTRY_SEPARATOR.to_owned())).push(
            text(note)
                .size(font_size::SMALL)
                .color(palette.primary_button().0)
                .wrapping(text::Wrapping::None),
        );
    }
    info.into()
}

fn mail_place_line<'a, M: Clone + 'a>(
    place: String,
    filed_today: Option<String>,
    waiting: Option<String>,
    activity: Option<String>,
    on_activity: M,
    palette: &Palette,
) -> Element<'a, M> {
    let small = |content: String| {
        text(content)
            .size(font_size::SMALL)
            .wrapping(text::Wrapping::None)
    };
    let separator = || small(ENTRY_SEPARATOR.to_owned()).color(palette.dim_text);
    let waiting_ink = ncrs_ui_kit::theme::hermes_state_color(
        palette,
        ncrs_ui_kit::hermes_state::HermesFileState::Inquiry,
    );
    let mut line = row![small(place).color(palette.dim_text)];
    if let Some(filed) = filed_today {
        line = line
            .push(separator())
            .push(small(filed).color(palette.dim_text));
    }
    if let Some(waits) = waiting {
        line = line.push(separator()).push(small(waits).color(waiting_ink));
    }
    if let Some(link_label) = activity {
        line = line.push(separator()).push(
            button(small(link_label).color(palette.accent))
                .padding(0)
                .on_press(on_activity)
                .style(theme::link_button(palette)),
        );
    }
    line.into()
}

/// The width of one space of the monospace font at the small size.
const WORD_GAP: f32 = 6.0;

fn mail_trouble_note<'a, M: Clone + 'a>(
    trouble: String,
    on_press: M,
    after_sync: bool,
    palette: &Palette,
) -> Element<'a, M> {
    let padding = if after_sync {
        iced::Padding::new(0.0)
            .right(FIELD_PADDING_X)
            .left(WORD_GAP)
    } else {
        iced::Padding::from([0.0, FIELD_PADDING_X])
    };
    container(
        button(
            text(trouble)
                .size(font_size::SMALL)
                .color(palette.error)
                .wrapping(text::Wrapping::None),
        )
        .padding(0)
        .style(theme::icon_button(palette))
        .on_press(on_press),
    )
    .padding(padding)
    .into()
}

/// Renders a read error in the current language. The path comes from the panel
/// that failed, the reason from the OS; both templates name their placeholders
/// identically in every language, so word order is free to differ.
fn format_error(
    error: &ReadError,
    path: &std::path::Path,
    lang: Language,
    blocked_by_sandbox: bool,
) -> String {
    let msg = match error {
        ReadError::CannotRead { .. } => Msg::ErrorCannotRead,
        ReadError::AccessBlocked { .. } if blocked_by_sandbox => Msg::ErrorAccessBlockedSandbox,
        ReadError::AccessBlocked { .. } => Msg::ErrorAccessBlocked,
        ReadError::TaskFailed { .. } => Msg::ErrorTaskFailed,
        ReadError::EntriesLeftOut { .. } => Msg::ErrorArchiveEntriesLeftOut,
        ReadError::ArchiveEncrypted => Msg::ErrorArchiveEncrypted,
        ReadError::ArchiveDictionaryTooLarge => Msg::ErrorArchiveDictionaryTooLarge,
        ReadError::RemoteDisconnected { .. } => Msg::ErrorRemoteDisconnected,
        ReadError::RemoteTimeout { .. } => Msg::ErrorRemoteTimeout,
        ReadError::Remote { .. } => Msg::ErrorRemoteFailed,
    };
    let reason = match error {
        ReadError::CannotRead { kind, reason } => {
            ncrs_ui_kit::io_reason::io_reason_text(*kind, reason, lang)
        }
        ReadError::AccessBlocked { reason }
        | ReadError::TaskFailed { reason }
        | ReadError::Remote { reason } => reason.clone(),
        ReadError::EntriesLeftOut { count } => count.to_string(),
        ReadError::RemoteDisconnected { server } => server.to_string(),
        ReadError::RemoteTimeout { host } => host.clone(),
        ReadError::ArchiveEncrypted | ReadError::ArchiveDictionaryTooLarge => String::new(),
    };
    lang.text(msg)
        .replace("{path}", &path.display().to_string())
        .replace("{reason}", &reason)
        .replace("{error}", &reason)
        .replace("{count}", &reason)
        .replace("{server}", &reason)
        .replace("{host}", &reason)
}

/// The mail place line with its link, and the sync text: the open mail list's own, else the
/// one the file panels remember.
type MailLine<M> = (String, Option<String>, Option<String>, Option<String>, M);
type MailBarParts<M> = (
    Option<MailLine<M>>,
    Option<String>,
    Option<Result<String, String>>,
);

fn mail_line_and_sync<M>(
    mail: Option<MailStatus<M>>,
    file_panels_sync: Option<String>,
) -> MailBarParts<M> {
    match mail {
        Some(status) => (
            Some((
                status.place,
                status.filed_today,
                status.waiting,
                status.activity,
                status.on_activity,
            )),
            status.sync,
            status.outcome,
        ),
        None => (None, file_panels_sync, None),
    }
}

// A failing assertion in a test is the signal, so `unwrap` belongs here; the
// lint is meant for the production paths.
mod hermes_line;
#[cfg(test)]
mod tests;
