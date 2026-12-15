//! The drive menu for Alt+F1 and Alt+F2: one row per place, the highlighted one
//! is where Enter goes. Below the drives come the favourite folders.

use std::path::{Path, PathBuf};

use iced::widget::{column, Column};
use iced::{Element, Size};

use ncrs_core::PanelSide;
use ncrs_fs::remote::ServerId;
use ncrs_fs::Volume;
use ncrs_i18n::{fill_template, FuturamaName, Language, Msg};
use ncrs_ui_kit::frame::{self, DialogSize, Frame, KeyHints, PageHint};
use ncrs_ui_kit::kit::ENTER_KEY;
use ncrs_ui_kit::palette::Palette;
use ncrs_ui_kit::place_row_alert::place_row_alert;
use ncrs_ui_kit::theme::{font_size, spacing};
use ncrs_ui_kit::{format, kit};

/// Medium rather than large: the list is short, and a large frame would be
/// mostly empty.
const SIZE: DialogSize = DialogSize::Medium;

/// Rows shown at once. A list longer than this scrolls with the highlight, so
/// the dialog stays inside the window with many mounts.
const VISIBLE_ROWS: usize = 16;

/// The name column takes two parts of five, the path three.
const NAME_SHARE: f32 = 0.4;
const PATH_SHARE: f32 = 0.6;

/// A favourite folder as the menu lists it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FavouriteRow {
    pub path: PathBuf,
    /// Whether the folder existed when the menu opened. A missing one stays in
    /// the list, dimmed.
    pub present: bool,
}

impl FavouriteRow {
    /// The last component; a root has none and shows the whole path.
    fn name(&self) -> String {
        self.path.file_name().map_or_else(
            || self.path.to_string_lossy().into_owned(),
            |name| name.to_string_lossy().into_owned(),
        )
    }
}

/// What a row of the Mailboxes group opens.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum MailboxKind {
    /// One folder of one account.
    #[default]
    Folder,
    /// The row that comes first: the inboxes of all `accounts` together.
    AllInboxes { accounts: usize },
}

/// How a mailbox stands, as the row says it.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub enum MailboxState {
    #[default]
    Quiet,
    /// Mails that are not read yet.
    New(usize),
    /// The account is out of reach; the word is the one the status bar uses,
    /// e.g. "Passwort abgelehnt".
    Trouble(String),
}

/// A folder of a mail account as the menu lists it, or the row of all inboxes.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct MailboxRow {
    pub kind: MailboxKind,
    pub account: String,
    pub folder: String,
    pub name: String,
    pub address: String,
    pub state: MailboxState,
}

impl MailboxRow {
    /// The name column: the row of all inboxes is named by the menu.
    fn shown_name(&self, lang: Language) -> String {
        match self.kind {
            MailboxKind::AllInboxes { .. } => lang.text(Msg::VolumesMailboxesAllInboxes).to_owned(),
            MailboxKind::Folder => self.name.clone(),
        }
    }

    /// The path column: the address with "N neu" or the state word; for the
    /// row of all inboxes, how many accounts there are and how many mails
    /// are new.
    pub fn shown_detail(&self, lang: Language) -> String {
        if let MailboxKind::AllInboxes { accounts } = self.kind {
            let new = match self.state {
                MailboxState::New(count) => count,
                MailboxState::Quiet | MailboxState::Trouble(_) => 0,
            };
            let template = if accounts == 1 {
                Msg::VolumesMailboxesSummaryOne
            } else {
                Msg::VolumesMailboxesSummaryOther
            };
            return fill_template(
                lang.text(template),
                &[
                    ("{accounts}", &format::grouped(accounts as u64, lang)),
                    ("{new}", &format::grouped(new as u64, lang)),
                ],
            );
        }
        match &self.state {
            MailboxState::Quiet => self.address.clone(),
            MailboxState::New(count) => format!(
                "{} \u{b7} {}",
                self.address,
                fill_template(
                    lang.text(Msg::VolumesMailboxNew),
                    &[("{count}", &format::grouped(*count as u64, lang))],
                )
            ),
            MailboxState::Trouble(word) => word.clone(),
        }
    }
}

/// A server as the menu lists it: a saved one, or one connected now.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ServerRow {
    pub label: String,
    /// The address, which is also the path the panel is sent to.
    pub url: PathBuf,
    pub server: ServerId,
    /// The connection is open at the moment.
    pub connected: bool,
}

const OPEN_HINT: PageHint = PageHint {
    key: ENTER_KEY,
    verb: Msg::VolumesHintOpen,
};

const SERVER_HINTS: &[PageHint] = &[
    OPEN_HINT,
    PageHint {
        key: if cfg!(target_os = "macos") {
            "⌫"
        } else {
            "Del"
        },
        verb: Msg::VolumesHintDisconnect,
    },
];

/// The footer names the key that removes a favourite only while one is
/// highlighted.
const FAVOURITE_HINTS: &[PageHint] = &[
    OPEN_HINT,
    PageHint {
        // The Mac key that sends Backspace is labelled ⌫ and has no Del.
        key: if cfg!(target_os = "macos") {
            "⌫"
        } else {
            "Del"
        },
        verb: Msg::VolumesHintRemoveFavourite,
    },
];
const NO_HINTS: &[PageHint] = &[OPEN_HINT];

/// Index of the first line shown when the line at `position` is highlighted:
/// the window only moves once the highlight would leave it. Lines are the
/// drives, then the heading of the favourites and the favourites, then the
/// heading of the servers and the servers, then a rule and the trash.
pub fn first_visible(position: usize) -> usize {
    (position + 1).saturating_sub(VISIBLE_ROWS)
}

enum Line<'a> {
    Drive(usize, &'a Volume),
    Heading(Msg),
    Favourite(usize, &'a FavouriteRow),
    Mailbox(usize, &'a MailboxRow),
    Server(usize, &'a ServerRow),
    /// The rule above the trash row.
    Divider,
    Trash(usize, Msg),
}

impl Line<'_> {
    /// The row of `selected` this line is, if it is one.
    fn row(&self) -> Option<usize> {
        match self {
            Self::Drive(index, _)
            | Self::Favourite(index, _)
            | Self::Mailbox(index, _)
            | Self::Server(index, _)
            | Self::Trash(index, _) => Some(*index),
            Self::Heading(_) | Self::Divider => None,
        }
    }
}

/// What the menu lists, in this order.
#[derive(Debug, Clone, Copy)]
pub struct MenuRows<'a> {
    pub volumes: &'a [Volume],
    pub favourites: &'a [FavouriteRow],
    pub mailboxes: &'a [MailboxRow],
    pub servers: &'a [ServerRow],
    /// The last row: the trash, named for what this build can show of it.
    pub trash: Option<Msg>,
    /// Paths under it are shown with `~`, which leaves more room for the folder name.
    pub home: &'a Path,
}

/// What a click on a row and closing the menu send.
pub struct MenuMessages<'a, Message> {
    pub on_click: Box<dyn Fn(usize) -> Message + 'a>,
    pub on_close: Message,
}

impl<Message> std::fmt::Debug for MenuMessages<'_, Message> {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("MenuMessages").finish_non_exhaustive()
    }
}

fn home_shortened(path: &str, home: &Path) -> String {
    format::home_relative(Path::new(path), home)
}

/// How many characters of a row's text fit into `width`: measured at the size the rows draw
/// in, so a cut text ends in "…" instead of being clipped by the row.
fn row_chars(width: f32) -> usize {
    (width / format::estimated_text_width(1, font_size::BODY))
        .floor()
        .max(1.0) as usize
}

pub fn view<'a, Message: Clone + 'a>(
    side: PanelSide,
    listed: MenuRows<'a>,
    selected: usize,
    window: Size,
    lang: Language,
    palette: &Palette,
    messages: MenuMessages<'a, Message>,
) -> Element<'a, Message> {
    let MenuMessages { on_click, on_close } = messages;
    let MenuRows {
        volumes,
        favourites,
        mailboxes,
        servers,
        trash,
        home,
    } = listed;
    let (subtitle, theme_name) = match side {
        PanelSide::Left => (Msg::VolumesSubtitleLeft, FuturamaName::ActionDriveMenuLeft),
        PanelSide::Right => (
            Msg::VolumesSubtitleRight,
            FuturamaName::ActionDriveMenuRight,
        ),
    };
    let mut lines: Vec<Line<'a>> = volumes
        .iter()
        .enumerate()
        .map(|(index, volume)| Line::Drive(index, volume))
        .collect();
    if !favourites.is_empty() {
        lines.push(Line::Heading(Msg::VolumesFavouritesHeading));
        lines.extend(
            favourites
                .iter()
                .enumerate()
                .map(|(index, row)| Line::Favourite(volumes.len() + index, row)),
        );
    }
    if !mailboxes.is_empty() {
        lines.push(Line::Heading(Msg::VolumesMailboxesHeading));
        let before = volumes.len() + favourites.len();
        lines.extend(
            mailboxes
                .iter()
                .enumerate()
                .map(|(index, row)| Line::Mailbox(before + index, row)),
        );
    }
    if !servers.is_empty() {
        lines.push(Line::Heading(Msg::VolumesServersHeading));
        let before = volumes.len() + favourites.len() + mailboxes.len();
        lines.extend(
            servers
                .iter()
                .enumerate()
                .map(|(index, row)| Line::Server(before + index, row)),
        );
    }
    if let Some(label) = trash {
        lines.push(Line::Divider);
        lines.push(Line::Trash(
            volumes.len() + favourites.len() + mailboxes.len() + servers.len(),
            label,
        ));
    }
    let position = lines
        .iter()
        .position(|line| line.row() == Some(selected))
        .unwrap_or(0);
    let first = first_visible(position);
    let row_width = frame::content_width(SIZE, window) - 2.0 * spacing::CELL_PADDING_X;
    let name_chars = row_chars(row_width * NAME_SHARE);
    let path_chars = row_chars(row_width * PATH_SHARE);
    let missing = lang.text(Msg::VolumesMissing);
    let rows = lines
        .into_iter()
        .skip(first)
        .take(VISIBLE_ROWS)
        .map(|line| {
            let (index, name, path, present) = match line {
                Line::Heading(title) => return kit::group_heading(lang.text(title), palette),
                Line::Divider => return kit::divider(palette),
                Line::Trash(index, label) => {
                    (index, lang.text(label).to_owned(), String::new(), true)
                }
                Line::Drive(index, volume) => (
                    index,
                    volume.name.clone(),
                    drive_path_text(volume, lang),
                    true,
                ),
                Line::Favourite(index, row) => (
                    index,
                    row.name(),
                    row.path.to_string_lossy().into_owned(),
                    row.present,
                ),
                Line::Mailbox(index, row) => {
                    if let MailboxState::Trouble(word) = &row.state {
                        let alert = format::ellipsize_end(word, path_chars);
                        return place_row_alert(
                            format::ellipsize_end(&row.shown_name(lang), name_chars),
                            alert,
                            String::new(),
                            index == selected,
                            on_click(index),
                            palette,
                        );
                    }
                    (index, row.shown_name(lang), row.shown_detail(lang), true)
                }
                Line::Server(index, row) => {
                    let name = if row.connected {
                        format!("{} ({})", row.label, lang.text(Msg::VolumesServerConnected))
                    } else {
                        row.label.clone()
                    };
                    (index, name, row.url.to_string_lossy().into_owned(), true)
                }
            };
            let is_selected = index == selected;
            let shown_name = if present {
                format::ellipsize_end(&name, name_chars)
            } else {
                format!("{} ({missing})", format::ellipsize_end(&name, name_chars))
            };
            kit::place_row(
                shown_name,
                format::ellipsize_path_middle(&home_shortened(&path, home), path_chars),
                present,
                is_selected,
                on_click(index),
                palette,
            )
        });

    let on_favourite = !favourites.is_empty()
        && (volumes.len()..volumes.len() + favourites.len()).contains(&selected);
    let on_connected_server = selected
        .checked_sub(volumes.len() + favourites.len() + mailboxes.len())
        .and_then(|index| servers.get(index))
        .is_some_and(|row| row.connected);
    Frame::new(
        lang.text(subtitle),
        column![Column::with_children(rows)],
        SIZE,
        window,
        lang,
        palette,
    )
    .title_theme(lang.futurama_name(theme_name))
    .on_close(on_close)
    // Enter goes to the highlighted row, which the content defines.
    .hints(KeyHints {
        enter: true,
        ..KeyHints::default()
    })
    .page_hints(if on_favourite {
        FAVOURITE_HINTS
    } else if on_connected_server {
        SERVER_HINTS
    } else {
        NO_HINTS
    })
    .into_element()
}

/// The path column of a drive: where it is mounted, or that it is not.
fn drive_path_text(volume: &Volume, lang: Language) -> String {
    if volume.unmounted.is_some() {
        lang.text(Msg::VolumesNotMounted).to_owned()
    } else {
        volume.path.to_string_lossy().into_owned()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn row(state: MailboxState) -> MailboxRow {
        MailboxRow {
            kind: MailboxKind::Folder,
            account: "firma".into(),
            folder: "INBOX".into(),
            name: "Firma".into(),
            address: "marc@firma.test".into(),
            state,
        }
    }

    #[test]
    fn an_account_in_trouble_shows_only_its_state_word() {
        let detail =
            row(MailboxState::Trouble("Passwort abgelehnt".into())).shown_detail(Language::German);

        assert_eq!(detail, "Passwort abgelehnt");
    }

    #[test]
    fn an_account_with_new_mail_says_how_many() {
        assert_eq!(
            row(MailboxState::New(4)).shown_detail(Language::German),
            "marc@firma.test \u{b7} 4 neu"
        );
        assert_eq!(
            row(MailboxState::Quiet).shown_detail(Language::German),
            "marc@firma.test"
        );
    }

    #[test]
    fn the_row_of_all_inboxes_counts_accounts_and_new_mails() {
        let mut all = row(MailboxState::New(23));
        all.kind = MailboxKind::AllInboxes { accounts: 3 };
        assert_eq!(all.shown_detail(Language::German), "3 Konten \u{b7} 23 neu");
        assert_eq!(all.shown_name(Language::German), "Alle Posteingänge");

        all.kind = MailboxKind::AllInboxes { accounts: 1 };
        assert_eq!(all.shown_detail(Language::German), "1 Konto \u{b7} 23 neu");
    }

    #[test]
    fn a_drive_that_is_not_mounted_says_so_in_the_path_column() {
        let mounted = Volume {
            name: "Stick".into(),
            path: PathBuf::from("/media/stick"),
            unmounted: None,
        };
        let plugged_in = Volume {
            name: "sdb1".into(),
            path: PathBuf::from("/dev/sdb1"),
            unmounted: Some(ncrs_fs::BlockDevice::new("/dev/sdb1")),
        };
        assert_eq!(drive_path_text(&mounted, Language::German), "/media/stick");
        assert_eq!(
            drive_path_text(&plugged_in, Language::German),
            "nicht eingehängt"
        );
        assert_eq!(
            drive_path_text(&plugged_in, Language::English),
            "not mounted"
        );
    }
}
