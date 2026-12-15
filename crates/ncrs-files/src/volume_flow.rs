//! Opening the drive menu, the favourites in it and the way out of it.

use std::path::{Path, PathBuf};

use ncrs_core::PanelSide;
use ncrs_fs::remote::ServerId;
use ncrs_fs::Volume;
use ncrs_i18n::{fill_template, Language, Msg};

use crate::action::Action;
use crate::state::Panels;
use crate::volumes::VolumeMenu;
use crate::volumes_view::{FavouriteRow, MailboxKind, MailboxRow, ServerRow};

/// What the app reads for the drive menu, off the UI thread: listing the
/// drives and looking at the favourites touches the disks.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct VolumeFacts {
    pub volumes: Vec<Volume>,
    /// The saved servers, in the order of the file; `connected` is not set yet.
    pub saved_servers: Vec<ServerRow>,
    pub connected: Vec<ServerId>,
    /// What the trash row is called, `None` in a build without a trash.
    pub trash: Option<Msg>,
    /// The pinned folders, each with whether it is there.
    pub favourites: Vec<FavouriteRow>,
    /// One row per folder of each mail account.
    pub mailboxes: Vec<MailboxRow>,
}

/// The servers the drive menu lists: the saved ones in the order of the
/// file, then those connected now that are not saved, by name.
pub fn server_rows(saved: Vec<ServerRow>, connected: &[ServerId]) -> Vec<ServerRow> {
    let mut rows: Vec<ServerRow> = saved
        .into_iter()
        .map(|row| ServerRow {
            connected: connected.contains(&row.server),
            ..row
        })
        .collect();
    let mut others: Vec<ServerRow> = connected
        .iter()
        .filter(|open| !rows.iter().any(|row| row.server == **open))
        .map(|server| ServerRow {
            label: server.to_string(),
            url: server.root_path(),
            server: server.clone(),
            connected: true,
        })
        .collect();
    others.sort_by(|a, b| a.label.cmp(&b.label));
    rows.extend(others);
    rows
}

/// Where a favourite leads, or the error to show when the folder is gone.
/// The drive menu and the favourites bar open a favourite through this.
pub fn favourite_target(favourite: &FavouriteRow, lang: Language) -> Result<PathBuf, Action> {
    if favourite.present {
        return Ok(favourite.path.clone());
    }
    Err(Action::ShowError(fill_template(
        lang.text(Msg::ErrorFavouriteGone),
        &[("{path}", &favourite.path.display().to_string())],
    )))
}

fn favourite_notice(lang: Language, msg: Msg, path: &Path) -> Action {
    Action::ShowNotice(fill_template(
        lang.text(msg),
        &[("{path}", &path.display().to_string())],
    ))
}

impl Panels {
    /// Alt+F1 / Alt+F2: shows the drives, with the one `side` is on
    /// highlighted. The favourites are listed below the drives, so the menu is
    /// worth opening with only those. `on_favourites` puts the highlight on
    /// the first. Does nothing while a prompt or dialog holds the keyboard.
    pub fn open_volume_menu_on(
        &mut self,
        side: PanelSide,
        on_favourites: bool,
        overlay_is_open: bool,
        facts: VolumeFacts,
    ) {
        if overlay_is_open {
            return;
        }
        let favourites = facts.favourites;
        let servers = server_rows(facts.saved_servers, &facts.connected);
        if facts.volumes.is_empty()
            && favourites.is_empty()
            && facts.mailboxes.is_empty()
            && servers.is_empty()
        {
            return;
        }
        let mut menu = VolumeMenu::new(side, facts.volumes, &self.panel(side).path)
            .with_favourites(favourites)
            .with_mailboxes(facts.mailboxes)
            .with_servers(servers)
            .with_trash(facts.trash);
        if on_favourites {
            menu.selected = menu.volumes.len();
        }
        // A panel on a server opens the menu on that server.
        if let Some(current) = self.panel(side).remote() {
            if let Some(index) = menu.servers.iter().position(|row| row.server == current) {
                menu.selected =
                    menu.volumes.len() + menu.favourites.len() + menu.mailboxes.len() + index;
            }
        }
        self.volume_menu = Some(menu);
    }

    /// What to tell the user instead of opening the drive menu on the
    /// favourites, when there are none.
    pub fn no_favourites_notice(&self, lang: Language) -> Option<Action> {
        self.favourites
            .is_empty()
            .then(|| Action::ShowNotice(lang.text(Msg::StatusNoFavourites).to_owned()))
    }

    /// Starts a read of what the drive menu shows and returns the number its
    /// answer has to carry: an older answer is ignored.
    pub fn next_volume_menu_request(&mut self) -> u64 {
        self.volume_menu_request = self.volume_menu_request.wrapping_add(1);
        self.volume_menu_request
    }

    /// The folder under the cursor, else the folder of the panel: a file or
    /// `..` under the cursor means the panel's folder. `None` inside an
    /// archive, on a server and in a list of hits. Used by the favourites
    /// entry and "Open terminal here".
    pub fn local_folder_target(&self) -> Option<PathBuf> {
        let panel = self.active_panel();
        if panel.archive.is_some() || panel.remote().is_some() || panel.is_hit_list() {
            return None;
        }
        Some(match panel.selected_entry() {
            Some(entry) if entry.is_dir && !entry.is_parent => entry.path.clone(),
            _ => panel.path.clone(),
        })
    }

    /// What the favourites key and the context menu entry act on: the same
    /// folder, so the shortcut shown beside the entry does what the entry does.
    fn favourite_target(&self) -> PathBuf {
        self.local_folder_target()
            .unwrap_or_else(|| self.active_panel().path.clone())
    }

    pub fn add_favourite(&mut self, lang: Language) -> Action {
        let path = self.favourite_target();
        self.add_favourite_at(lang, path)
    }

    pub fn add_favourite_at(&mut self, lang: Language, path: PathBuf) -> Action {
        let msg = if self.favourites.contains(&path) {
            Msg::StatusFavouriteAlready
        } else {
            self.favourites.push(path.clone());
            Msg::StatusFavouriteAdded
        };
        favourite_notice(lang, msg, &path)
    }

    pub fn remove_favourite(&mut self, lang: Language) -> Action {
        let path = self.favourite_target();
        self.remove_favourite_at(lang, &path)
    }

    pub fn remove_favourite_at(&mut self, lang: Language, path: &Path) -> Action {
        let before = self.favourites.len();
        self.favourites.retain(|favourite| *favourite != path);
        let msg = if self.favourites.len() < before {
            Msg::StatusFavouriteRemoved
        } else {
            Msg::StatusFavouriteNotOne
        };
        favourite_notice(lang, msg, path)
    }

    /// Delete or Backspace in the drive menu. A drive row ignores it.
    pub fn remove_highlighted_row(&mut self, saved_servers: &[ServerId]) -> Vec<Action> {
        let Some(menu) = self.volume_menu.as_mut() else {
            return Vec::new();
        };
        let mut actions = Vec::new();
        if let Some(index) = menu.selected_favourite() {
            let removed = menu.favourites.remove(index);
            self.favourites.retain(|path| *path != removed.path);
            menu.selected = menu.selected.min(menu.last_row());
        } else if let Some(index) = menu.selected_server() {
            // A server is closed from its row. A saved one stays in the list,
            // a server that was only connected leaves it. Removing a saved
            // one is the settings' business.
            let listed = menu.servers.get(index).cloned();
            if let Some(row) = listed.filter(|candidate| candidate.connected) {
                if saved_servers.contains(&row.server) {
                    if let Some(shown) = menu.servers.get_mut(index) {
                        shown.connected = false;
                    }
                } else {
                    menu.servers.remove(index);
                    menu.selected = menu.selected.min(menu.last_row());
                }
                actions.push(Action::Disconnect(row.server));
            }
        }
        // Without drives, the last favourite leaves nothing to pick.
        if self
            .volume_menu
            .as_ref()
            .is_some_and(|open| open.row_count() == 0)
        {
            self.volume_menu = None;
        }
        actions
    }

    /// The mount of a plugged-in drive ended. A failure is shown in the status
    /// bar. A success opens the drive in `side`, unless the user has moved
    /// that panel since the mount started: then it stays where it is.
    pub fn device_mounted(
        &mut self,
        side: PanelSide,
        started_in: &Path,
        name: &str,
        result: Result<PathBuf, String>,
        lang: Language,
    ) -> Vec<Action> {
        match result {
            Err(reason) => vec![Action::ShowError(fill_template(
                lang.text(Msg::VolumesErrorMount),
                &[("{name}", name), ("{reason}", &reason)],
            ))],
            Ok(_) if self.panel(side).path != started_in => Vec::new(),
            Ok(mount_point) => {
                self.active = side;
                vec![
                    Action::ClearMessages,
                    Action::Load {
                        side,
                        path: mount_point,
                        select: None,
                    },
                ]
            }
        }
    }

    /// Closes the menu and takes its panel to the highlighted drive, as any
    /// directory change does: a failing read shows its error in the status bar.
    pub fn go_to_selected_volume(&mut self, lang: Language) -> Vec<Action> {
        let Some(menu) = self.volume_menu.take() else {
            return Vec::new();
        };
        if menu.selected_trash() {
            return vec![Action::OpenTrash(menu.side)];
        }
        if let Some(row) = menu
            .selected_mailbox()
            .and_then(|index| menu.mailboxes.get(index))
        {
            self.active = menu.side;
            return vec![match row.kind {
                MailboxKind::AllInboxes { .. } => Action::OpenAllInboxes,
                MailboxKind::Folder => Action::OpenMailbox {
                    account: row.account.clone(),
                    folder: row.folder.clone(),
                },
            }];
        }
        if let Some((volume, device)) = menu
            .volumes
            .get(menu.selected)
            .and_then(|volume| volume.unmounted.as_ref().map(|device| (volume, device)))
        {
            self.active = menu.side;
            return vec![
                Action::ClearMessages,
                Action::MountDevice {
                    side: menu.side,
                    from: self.panel(menu.side).path.clone(),
                    name: volume.name.clone(),
                    device: device.clone(),
                },
            ];
        }
        let target: PathBuf = match menu.volumes.get(menu.selected) {
            Some(volume) => volume.path.clone(),
            None if menu.selected_server().is_some() => {
                let Some(row) = menu
                    .selected_server()
                    .and_then(|index| menu.servers.get(index))
                else {
                    return Vec::new();
                };
                row.url.clone()
            }
            None => {
                let Some(favourite) = menu
                    .selected
                    .checked_sub(menu.volumes.len())
                    .and_then(|index| menu.favourites.get(index))
                else {
                    return Vec::new();
                };
                match favourite_target(favourite, lang) {
                    Ok(path) => path,
                    Err(error) => return vec![error],
                }
            }
        };
        self.active = menu.side;
        vec![
            Action::ClearMessages,
            Action::Load {
                side: menu.side,
                path: target,
                select: None,
            },
        ]
    }
}

#[cfg(test)]
mod local_folder_target_tests {
    use super::*;
    use crate::panel::PanelState;
    use ncrs_core::FileEntry;

    fn entry(name: &str, is_dir: bool, is_parent: bool) -> FileEntry {
        FileEntry {
            name: name.into(),
            path: Path::new("/data").join(name),
            is_dir,
            is_symlink: false,
            is_parent,
            size: 0,
            modified: None,
            folder_size: None,
            details: Default::default(),
        }
    }

    fn panels_with(entries: Vec<FileEntry>) -> Panels {
        let mut left = PanelState::new(PathBuf::from("/data"));
        left.entries = entries;
        Panels::new(
            left,
            PanelState::new(PathBuf::from("/other")),
            PanelSide::Left,
        )
    }

    #[test]
    fn a_folder_under_the_cursor_is_the_target() {
        let panels = panels_with(vec![entry("my photos", true, false)]);
        assert_eq!(
            panels.local_folder_target(),
            Some(PathBuf::from("/data/my photos"))
        );
    }

    #[test]
    fn a_file_or_the_parent_entry_means_the_folder_of_the_panel() {
        for under_cursor in [entry("a.txt", false, false), entry("..", true, true)] {
            let panels = panels_with(vec![under_cursor]);
            assert_eq!(panels.local_folder_target(), Some(PathBuf::from("/data")));
        }
    }

    #[test]
    fn inside_an_archive_there_is_no_folder() {
        let mut panels = panels_with(Vec::new());
        panels.left.archive = Some(PathBuf::from("/data/a.zip"));
        assert_eq!(panels.local_folder_target(), None);
    }
}

#[cfg(test)]
mod mailbox_row_tests {
    use super::*;
    use crate::panel::PanelState;
    use crate::volumes_view::MailboxState;

    fn mailbox(account: &str, folder: &str) -> MailboxRow {
        MailboxRow {
            kind: MailboxKind::Folder,
            account: account.into(),
            folder: folder.into(),
            name: account.into(),
            address: format!("{account}@example.test"),
            state: MailboxState::Quiet,
        }
    }

    #[test]
    fn choosing_all_inboxes_opens_the_mail_tab_on_them() {
        let mut all = mailbox("", "");
        all.kind = MailboxKind::AllInboxes { accounts: 2 };
        let mut panels = panels_with_menu(vec![all, mailbox("privat", "INBOX")]);

        assert_eq!(
            panels.go_to_selected_volume(Language::English),
            vec![Action::OpenAllInboxes]
        );
    }

    fn panels_with_menu(mailboxes: Vec<MailboxRow>) -> Panels {
        let mut panels = Panels::new(
            PanelState::new(PathBuf::from("/data")),
            PanelState::new(PathBuf::from("/other")),
            PanelSide::Left,
        );
        panels.open_volume_menu_on(
            PanelSide::Left,
            false,
            false,
            VolumeFacts {
                mailboxes,
                ..VolumeFacts::default()
            },
        );
        panels
    }

    #[test]
    fn a_menu_with_only_mailboxes_opens() {
        assert!(panels_with_menu(vec![mailbox("privat", "INBOX")])
            .volume_menu
            .is_some());
        assert!(panels_with_menu(Vec::new()).volume_menu.is_none());
    }

    #[test]
    fn choosing_a_mailbox_opens_it() {
        let mut panels =
            panels_with_menu(vec![mailbox("privat", "INBOX"), mailbox("gmail", "Work")]);
        if let Some(menu) = panels.volume_menu.as_mut() {
            menu.selected = 1;
        }
        assert_eq!(
            panels.go_to_selected_volume(Language::English),
            vec![Action::OpenMailbox {
                account: "gmail".into(),
                folder: "Work".into(),
            }]
        );
        assert!(panels.volume_menu.is_none());
    }
}

#[cfg(test)]
mod device_mount_tests {
    use super::*;
    use crate::panel::PanelState;
    use ncrs_fs::BlockDevice;

    fn panels_with_a_plugged_in_drive() -> Panels {
        let mut panels = Panels::new(
            PanelState::new(PathBuf::from("/data")),
            PanelState::new(PathBuf::from("/other")),
            PanelSide::Left,
        );
        let stick = Volume {
            name: "STICK".into(),
            path: PathBuf::from("/dev/sdb1"),
            unmounted: Some(BlockDevice::new("/dev/sdb1")),
        };
        panels.open_volume_menu_on(
            PanelSide::Left,
            false,
            false,
            VolumeFacts {
                volumes: vec![stick],
                ..VolumeFacts::default()
            },
        );
        panels
    }

    #[test]
    fn enter_on_a_plugged_in_drive_asks_for_the_mount_instead_of_a_load() {
        let mut panels = panels_with_a_plugged_in_drive();
        assert_eq!(
            panels.go_to_selected_volume(Language::English),
            vec![
                Action::ClearMessages,
                Action::MountDevice {
                    side: PanelSide::Left,
                    from: PathBuf::from("/data"),
                    name: "STICK".into(),
                    device: BlockDevice::new("/dev/sdb1"),
                }
            ]
        );
        assert!(panels.volume_menu.is_none());
    }

    #[test]
    fn a_finished_mount_opens_the_drive_where_the_panel_still_is() {
        let mut panels = panels_with_a_plugged_in_drive();
        assert_eq!(
            panels.device_mounted(
                PanelSide::Left,
                Path::new("/data"),
                "STICK",
                Ok(PathBuf::from("/media/marc/STICK")),
                Language::English,
            ),
            vec![
                Action::ClearMessages,
                Action::Load {
                    side: PanelSide::Left,
                    path: PathBuf::from("/media/marc/STICK"),
                    select: None,
                }
            ]
        );
    }

    #[test]
    fn a_late_mount_does_not_pull_a_panel_away_from_where_the_user_went() {
        let mut panels = panels_with_a_plugged_in_drive();
        assert!(panels
            .device_mounted(
                PanelSide::Left,
                Path::new("/somewhere/else"),
                "STICK",
                Ok(PathBuf::from("/media/marc/STICK")),
                Language::English,
            )
            .is_empty());
    }

    #[test]
    fn a_failed_mount_shows_the_system_text_in_the_status_bar_even_when_late() {
        let mut panels = panels_with_a_plugged_in_drive();
        for started_in in ["/data", "/somewhere/else"] {
            assert_eq!(
                panels.device_mounted(
                    PanelSide::Left,
                    Path::new(started_in),
                    "STICK",
                    Err("Not authorized".into()),
                    Language::English,
                ),
                vec![Action::ShowError(
                    "STICK could not be mounted: Not authorized".into()
                )]
            );
        }
    }
}
