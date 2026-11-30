# ncrs

[![CI](https://github.com/CosmicDriftGameStudio/ncrs/actions/workflows/ci.yml/badge.svg)](https://github.com/CosmicDriftGameStudio/ncrs/actions/workflows/ci.yml)
[![Release](https://img.shields.io/github/v/release/CosmicDriftGameStudio/ncrs?label=release)](https://github.com/CosmicDriftGameStudio/ncrs/releases/latest)
[![Discord](https://img.shields.io/badge/discord-join-5865F2?logo=discord&logoColor=white)](https://discord.gg/n97fs3n3H8)
[![License: MIT](https://img.shields.io/badge/license-MIT-blue.svg)](LICENSE)
[![Rust](https://img.shields.io/badge/rust-1.98%2B-orange.svg)](rust-toolchain.toml)
[![Quality Gate](https://sonarcloud.io/api/project_badges/measure?project=CosmicDriftGameStudio_ncrs&metric=alert_status)](https://sonarcloud.io/summary/new_code?id=CosmicDriftGameStudio_ncrs)
[![Security Rating](https://sonarcloud.io/api/project_badges/measure?project=CosmicDriftGameStudio_ncrs&metric=security_rating)](https://sonarcloud.io/summary/new_code?id=CosmicDriftGameStudio_ncrs)
[![Maintainability Rating](https://sonarcloud.io/api/project_badges/measure?project=CosmicDriftGameStudio_ncrs&metric=sqale_rating)](https://sonarcloud.io/summary/new_code?id=CosmicDriftGameStudio_ncrs)

A fast, keyboard-first **dual-panel file manager**, written in Rust
with [iced](https://iced.rs) 0.14 (GPU-accelerated, cross-platform native UI).
It has Git in the panels, folder compare, batch rename, encrypted notes, archives
and SFTP, reads your mail, and its assistant Hermes files letters, invoices and mail
attachments into your own folders with a language model that runs on your machine.

![ncrs with two panels](docs/screenshots/main.png)

The architecture follows the principles of editors like Zed: async I/O, message-driven
state, pure views, and a strict separation between UI components, filesystem layer and
application state.

The dual-panel navigator, the file operations, archives, SFTP servers, color
themes and localization with per-string translator context work, and there is a
[config file](#configuration) with programs and keys. [Hermes](#filing), which
reads PDFs and scans and files them by your rules, is a beta. Old planning
notes are kept in [docs/history/](docs/history/), not maintained; what ncrs sends over the
network and what it stores is in [PRIVACY.md](PRIVACY.md).

## Install

| System | Command |
| --- | --- |
| macOS | `brew install --cask cosmicdriftgamestudio/ncrs/ncrs`, after adding the tap below |
| macOS (App Store) | [Mac App Store](https://apps.apple.com/app/id6828066808), 14 days free, then a one-time purchase; macOS 13 or later; runs in Apple's sandbox |
| Debian, Ubuntu | `sudo apt install ncrs`, after adding the repository below |
| Fedora | `sudo dnf install ncrs`, after adding the repository below |
| openSUSE | `sudo zypper install ncrs`, after adding the repository below |

On macOS, add the tap once. Homebrew only loads casks from a tap it was told
to trust:

```bash
brew tap CosmicDriftGameStudio/ncrs
brew trust --cask cosmicdriftgamestudio/ncrs/ncrs
brew install --cask cosmicdriftgamestudio/ncrs/ncrs
```

On Debian and Ubuntu, add the key and the repository once:

```bash
sudo curl -fsSLo /etc/apt/keyrings/ncrs.asc https://packages.cosmicdriftgamestudio.com/ncrs.asc
echo "deb [signed-by=/etc/apt/keyrings/ncrs.asc] https://packages.cosmicdriftgamestudio.com/deb stable main" \
  | sudo tee /etc/apt/sources.list.d/ncrs.list
sudo apt update && sudo apt install ncrs
```

On Fedora (dnf imports the key on the first install):

```bash
sudo curl -fsSLo /etc/yum.repos.d/ncrs.repo https://packages.cosmicdriftgamestudio.com/ncrs.repo
sudo dnf install ncrs
```

On openSUSE:

```bash
sudo zypper addrepo https://packages.cosmicdriftgamestudio.com/ncrs.repo
sudo zypper install ncrs
```

From then on `apt upgrade`, `dnf upgrade` and `zypper update` pick up new
releases. The key's fingerprint is
`BD1B 15A6 1BEF B249 D7C2 5F22 1365 6CD9 3EB5 808F`; its expiry and rotation are
described in [docs/package-signing-key.md](docs/package-signing-key.md).

On Windows, and without a package manager on Linux and macOS, use the install
script:

```bash
curl -fsSL https://raw.githubusercontent.com/CosmicDriftGameStudio/ncrs/main/install.sh | sh
```

On Windows (PowerShell):

```powershell
irm https://raw.githubusercontent.com/CosmicDriftGameStudio/ncrs/main/install.ps1 | iex
```

The `.deb` and `.rpm` files are also attached to each [release](../../releases/latest)
for a one-off install without the repository
(`sudo apt install ./ncrs-x86_64-unknown-linux-gnu.deb`); pick the one for your
CPU (`x86_64` or `aarch64`). They pull in the libraries ncrs needs. The Linux binaries, packaged or
not, need glibc 2.39 or newer: Ubuntu 24.04, Debian 13, Fedora 40, openSUSE
Tumbleweed, Arch Linux and later. On an older distribution, build ncrs from
source (see [Build & run](#build--run)).

On macOS, Homebrew installs `ncrs.app` into Applications (Launchpad, Dock,
Spotlight) and puts `ncrs` on your `PATH`. The cask lives in the tap
[`CosmicDriftGameStudio/homebrew-ncrs`](https://github.com/CosmicDriftGameStudio/homebrew-ncrs);
it is not in homebrew-cask upstream. Each release opens the pull request that
bumps the cask there; it is merged by hand, so `brew` can lag a fresh release
for a while. Started from Finder, the Dock or Launchpad, the left panel opens
in `$HOME` instead of `/`. From a terminal it still opens in the working
directory.

`install.sh` installs into `~/.local/bin`, verifies the download checksum,
needs no `sudo`, and is safe to re-run. Remove it again with:

```bash
curl -fsSL https://raw.githubusercontent.com/CosmicDriftGameStudio/ncrs/main/install.sh | sh -s -- --uninstall
```

Set `NCRS_BIN_DIR` to install elsewhere, or `NCRS_REPO` if you fork it.

Every package, archive and the app contain the PDF library (pdfium) next to the
binary, so ncrs reads PDFs without anything else installed. `install.sh` and
`install.ps1` put it beside the installed binary.

## Screenshots

![The Mail tab with the list and the preview](docs/screenshots/mail.png)

The Mail tab: all inboxes in the left panel, the open mail and what Hermes did
with it in the right one. Sign-in, accounts and the rules for mail are in
Settings › Accounts and Settings › Sorting.

![Make space](docs/screenshots/space.png)

The Space tab measures the drive, lists what is safe to delete, which merged
worktrees can go (not in the App Store build), and what you decide yourself. Nothing is deleted before you
confirm.

![The favourites bar](docs/screenshots/favourites.png)

The favourites bar between the path tabs and the column headers: one slot per
favourite folder (as many as fit, the rest behind »), opened by a click or `Cmd`+`1` to `9`
(`Ctrl`+`1` to `9` on Linux and Windows). Right-click a slot to open it in the
other panel, move it or remove it. The Favourites settings page switches the bar
off and orders the folders.

![Two folders compared](docs/screenshots/compare.png)

"Compare folders" in the command list (`F1`) compares the two panels. A Compare
column marks what is the same, newer on one side or only on one side; the bar
above counts them, and "Only differences" hides the rest. Sync copies in either
or both directions; what it would delete is a list of its own you confirm, and
it goes to the trash. Deleting is off on servers and in archives.

![Batch rename with preview](docs/screenshots/batch-rename.png)

`Shift`+`F6` with two or more tagged entries renames them by a pattern: the
name or a part of it, a counter, the date modified, the date a photo was taken,
and for documents ncrs has read the sender, document date, kind and amount.
Find and replace takes regular expressions. The preview shows every new name
and marks clashes; "Undo rename" in the command list puts the old names back.

![The drive menu on Alt+F1](docs/screenshots/drive-menu.png)

The drive menu (`Alt+F1` for the left panel, `Alt+F2` for the right).
Below the drives it lists your favourite folders: add the active folder with
`Ctrl`+`D` (`Cmd`+`D` on macOS), remove one with `Del` (`⌫` on macOS) in the menu. A favourite whose folder is gone
stays in the list, dimmed, and says so when you pick it.

![The context menu](docs/screenshots/context-menu.png)

The context menu: right-click a row (`Ctrl`+click on a Mac), tap `Option` on its
own, or press `Shift`+`F10`. It acts on the tagged rows, else the cursor row.

![The search view](docs/screenshots/search.png)

The search (`Alt`+`F7` or `Cmd`+`Shift`+`F`, `Ctrl`+`Shift`+`F` on Linux and
Windows) takes the place of the active panel and searches below its directory.

![The delete dialog](docs/screenshots/delete.png)

F8 asks before it moves the tagged rows to the trash.

To get something back, open the trash view from the Lab (`F1`) or the last row of the drive menu: `Enter` puts the
cursor row (or the tagged rows) back where they were, creating a folder that is gone, and asks when the name is taken;
"Overwrite" moves the file in the way to the trash instead of deleting it. `Cmd`+`Z` (`Ctrl`+`Z` on Windows and Linux)
puts back what the last `F8` moved. On macOS the view lists what ncrs moved to the trash, recorded in `journal.toml`
next to `state.toml`; ncrs now moves files to the trash through the file manager itself, so the Finder's "Put Back"
may not offer those items. "Open the trash in the Finder" shows the rest. The App Store build restores the same way
into folders it may access; for any other folder the error offers to open the trash in the Finder.

![The German interface](docs/screenshots/main-de.png)

The same window in German, switched with F9.

## Features

- Two side-by-side file panels (left starts in the working directory, or `$HOME` when launched from Finder; right at `$HOME`)
- Multi-selection: tag rows with `Insert` or `Space` (or `Shift`+`Up`/`Down`, or Cmd/Ctrl-click), an operation applies to the tagged rows, or to
  the single row under the cursor when nothing is tagged
- Keyboard navigation, selection highlighting, auto-scrolling
- Columns per panel: name, icon, size, modified, created, type, extension, permissions, owner, group,
  access and link target, chosen from the header's context menu or the Columns settings page; drag a
  title edge for its width. Directories first, case-insensitive sort
- Font and size on the Appearance settings page; everything scales with the size
- "Permissions…" (`Alt`+`Cmd`+`R`) changes access rights of one or many entries, optionally of a
  folder's contents, in the background and without following links
- Folder sizes on request: "Compute folder sizes" in the command list or the
  context menu measures the tagged folders, the folder under the cursor, or every
  folder of the listing when the cursor is on `..`. The size column shows the
  value for the rest of the session; a `+` marks a size that missed unreadable
  parts
- `..` entry to go up; the directory you came from is re-selected
- Async directory loading (tokio blocking pool) – the UI never blocks
- Stale-result protection (fast navigation cannot show an outdated listing)
- Errors (e.g. *Permission denied*) are shown in the status bar – no panics
- Confirmations (e.g. *Path copied*) appear at the right of the status bar for three seconds
- The right end of the status bar shows the language, the theme and the app version; the version opens the Updates settings page, and a dot on it marks a newer release
- Mouse click selects a row and activates its panel; the wheel and the trackpad scroll the panel under the pointer
- Drive menu (`Alt`+`F1` / `Alt`+`F2`): jump a panel to the system volume, home, iCloud Drive and
  cloud storage folders such as Google Drive, OneDrive or Dropbox (macOS), mounted volumes or
  drive letters, the same places as in the Finder sidebar; see [Drives on macOS](#drives-on-macos)
- Search in file names and contents below a directory, in the panel, the way
  VS Code does it, with filters for the documents ncrs has read: see [Search](#search)
- Hermes (beta): ncrs reads PDFs, scans and photos, recognises sender, date and
  number and files them from your sources into your targets by your rules. With
  the built-in model everything stays on this computer. See [Filing](#filing)
- Mail: the Mail tab (`Cmd`+`Alt`+`M`, `Ctrl`+`Alt`+`M` on Linux and Windows) reads
  Outlook (you sign in in the browser), Gmail (an app password) and any IMAP
  account, set up under Settings › Accounts; passwords and tokens stay in the system
  keychain. Mails and their attachments are in the index and the search, and a file
  shows the mail it came from. The tab has the list, the reader, reply, files sent
  by mail and Hermes beside it. A mailbox can be a filing source, and a rule can
  move the mail afterwards; every run can be put back on the activity page. ncrs
  never deletes a mail by itself: `F8` and a confirmation do
- Make space: the Space tab shows why the disk is full and clears the part that
  is safe (build and cache folders that are made again, merged Git worktrees, except in the App Store build).
  What only you can judge, such as backups and downloads, stays yours to decide
- File lists show the tags of a document ncrs has read after its name (at most 3
  per file, then "+1"); the Tags page of the filing chooses which
- Dropping files from the Finder, Explorer or another file manager onto the window copies them
  into the active panel, with the same conflict questions as `F5`; the panel is outlined while
  the files are over the window. A drop always copies (move with `F6`). On Wayland the window
  library delivers no drops, so the feature is missing there.
- `Cmd`+`V` (`Ctrl`+`V` on Windows and Linux) pastes from the system clipboard into the active
  panel: files copied in the Finder or Explorer are copied like a drop, a picture is saved as a
  PNG and text as a TXT file after asking for the file name. "Copy files to the clipboard" in the
  command list (`F1`) puts the selected files on the clipboard for other apps; its key is
  `Cmd`+`C` (`Ctrl`+`C` on Windows and Linux). On Wayland, clipboard files, pictures and text are only read
  and written if the compositor supports the data-control protocol.
- Dragging the selection (the tagged rows, else the row under the cursor) onto the other panel opens
  the copy dialog (`F5`); with `Cmd` held (`Shift` on Windows and Linux) the move dialog (`F6`),
  with the same rules and conflict questions. On macOS and Windows the files can also be dragged
  out of the window into the Finder, Explorer or a browser upload, but only files on this
  computer's disk, not those from archives or servers. On Linux this is not available yet: the
  drag library needs GTK there.
- Archives (zip, tar, tar.gz, tar.zst, 7z) open with `Enter` and are browsed like folders; `F5`
  copies out of them, `Alt`+`F5` packs the selection into a new archive in the other panel,
  `F5` into an open archive adds to it and `F8` in one deletes entries (permanently).
  Moving into an archive and editing in it are refused; entries with `..` or absolute paths
  are left out. A change rewrites the whole archive into a temporary file next to it (free
  space of about its size is needed) and replaces the original only when that succeeded; a
  7z archive is recompressed completely, and tar extras (extended attributes, sub-second
  times) are not kept. Links and special files in the selection are skipped and counted.
  "Extract here" in the context menu unpacks an archive next to itself: one top-level entry lands
  as it is, anything else goes into a folder named after the archive; a name that is taken becomes
  `x 2`, never overwritten. "Pack…" in the context menu opens the pack dialog, where the format
  (zip, tar, tar.gz, tar.zst, 7z) is chosen
- Internal viewer: `F3` can show a file in a tab of ncrs instead of an external program, Markdown
  rendered (`Tab` switches to the source) and other text as text. Settings › Programs has "F3 by
  file type": for each list of extensions the first matching row says "Internal", "System" or an
  own program
- Notes: the "Notes" tab (command list, `F1`) keeps Markdown files in a folder as a tree, with a
  full-text search over all of them. "Note on file" (`Shift`+`Cmd`+`N`, `Shift`+`Ctrl`+`N` on Linux
  and Windows) opens a note that belongs to the file under the cursor, marks the file in the
  panel and, for a file in a place Hermes indexes, follows it when it is moved. A note is written
  while you type.
  On a wide window the editor sits left and the rendered note right; on a narrow one "View" and
  "Edit" switch. Notes can be encrypted (AES-256-GCM, the key in the system credential store, a
  recovery key for another computer); `Cmd`+`L` (`Ctrl`+`L`) or a click on the lock locks and
  unlocks, and Touch ID on macOS or Windows Hello on Windows confirms before the key is read.
  `Cmd`+`F` searches, `F7` makes a folder, `F4` edits, `←`/`→` fold folders. A sync folder is set
  under Settings › Notes
- Git: inside a repository the panel shows a status column per file (M, A, ?, D), a ⎇ mark on
  folders that are repositories, and the branch, ahead/behind and changed count in the status
  line. `Shift`+`Cmd`+`G` (`Shift`+`Ctrl`+`G` on Linux and Windows) opens a Git tab for the
  repository of the active panel, as many as you like: history graph, branches, tags and
  worktrees, commit details with +/− per file, side-by-side and unified diff, and a filter by
  message, author or SHA. With the git installed on your computer the tab also changes things:
  stage and unstage hunks or files, discard, commit, amend, undo; create, rename, check out and
  delete branches; fetch, pull, push; resolve merge and rebase conflicts block by block; stash.
  These write actions are off in the App Store build
- Many tabs: they shrink to fit and then page with ‹ ›, the active tab stays in view and the
  left and right path tabs stay pinned
- Open in ncrs from other apps: folders and files handed over by the Finder ("Open With"), the
  Explorer or the Linux file manager service open in the active panel, with the cursor on the file
- A favourites bar with the favourite folders that fit, the rest behind », `Cmd`+`1` to `9` (`Ctrl` on Linux and Windows)
- `Enter` and a double click open a file with the system's own program, like the Finder; a file
  that could run asks first. On macOS an app starts directly, and "Show package contents" enters it
- Compare two folders: a Compare column, counts, "Only differences" and a sync with an explicit
  delete list (to the trash)
- Batch rename (`Shift`+`F6` on two or more tagged entries) by a pattern with a preview and undo
- SFTP servers open like folders, with a password, an ssh key or the ssh-agent, and the host
  aliases of `~/.ssh/config`: "Connect to server…" in the command
  list, a saved server in the drive menu, or `sftp://user@host/path` in the path field.
  Browse, view (`F3`) and copy (`F5`) in both directions; see [SFTP servers](#sftp-servers)
- Localized UI (English/German) with a translator note on every string, so the UI can
  be translated mechanically without reading the code
- Runs on Linux, macOS and Windows

## Keyboard shortcuts

The defaults. Most of them can be changed in the keyboard shortcuts dialog (`Cmd`+`K`,
`Ctrl`+`K` on Linux and Windows) or in the config file, see [Keys](#keys).

| Key                | Action                                   |
|--------------------|------------------------------------------|
| `↑` / `↓`          | Move selection                           |
| `PgUp` / `PgDn`    | Move selection by one page (`Fn`+`↑`/`↓` on a Mac)  |
| `Cmd`+`↑` / `Cmd`+`↓` | Page up / down (`Ctrl` on Linux and Windows) |
| `Home` / `End`     | First / last entry                       |
| `Enter`            | Open the directory, or the file with the system's own program (a file that could run asks first) |
| `Cmd`+`1` … `9` / `Ctrl`+`1` … `9` | Open favourite 1 to 9 of the favourites bar in the active panel |
| Any letter or digit | Jump to the first entry whose name starts with what you type (a character within one second extends the prefix, `Q` included) |
| `Insert` / `Space` | Tag / untag the row, move down one      |
| `Shift`+`Up`/`Down`| Tag / untag the row, move up / down     |
| `*`                | Tag every row (except `..`)             |
| `+` / `-`          | Tag / untag the rows that match a pattern |
| `Cmd`+`G` / `Ctrl`+`G` | Go to path: the active panel opens the folder, or puts the cursor on the file |
| `Shift`+`Cmd`+`G` / `Shift`+`Ctrl`+`G` | Open a Git tab for the repository of the active panel |
| `Ctrl`+`*`         | Clear all tags                          |
| `Cmd`+`Z` / `Ctrl`+`Z` | Put back what the last `F8` moved to the trash |
| `Cmd`+`C` / `Ctrl`+`C` | Copy the tagged files (else the cursor row) to the clipboard as files, for the Finder, Explorer or another app |
| `Esc` (also `Ctrl`+`C` on a Mac) | Stop the running job; with a dialog open, use the Cancel button in the progress line |
| `Option`+`Cmd`+`C` / `Ctrl`+`Alt`+`C` | Copy the path of the tagged rows (else the cursor row) to the clipboard |
| `Ctrl`+`Cmd`+`C` / `Ctrl`+`Shift`+`C` | Copy the name of the tagged rows (else the cursor row) to the clipboard |
| Click the path in the status bar | Edit the path (`Enter` goes there, `~` is home, `Esc` puts the current path back); the icon beside it copies the folder path |
| `F2`               | Open the Hermes chat (Beta): open a folder and Hermes shows how it is ordered and suggests rules for it, saved only when you take them. The chat files nothing, but can put back the last run; `Esc` closes it |
| `Shift`+`F2`       | Focus the command line below the panels: `cd` changes the active panel's folder, any other command runs in the shell in that folder (the status bar shows its exit status; its output is not shown). `↑`/`↓` walk the commands of this session, `Esc` or `Shift`+`F2` goes back to the panels |
| `F3` / `F4`        | View / edit the file under the cursor: `F3` in the internal viewer or an external program, per file type (Settings › Programs, see [Configuration](#configuration)); `F4` in an external program. In the viewer tab `Tab` switches rendered / source, `Esc` closes it |
| `F5` / `F6`        | Copy / move to the other panel          |
| `Shift`+`F6`       | Rename the row under the cursor in place: `Enter` renames, `Esc` cancels. With two or more tagged entries: batch rename by a pattern |
| `Shift`+`Cmd`+`N` / `Shift`+`Ctrl`+`N` | Note on file: opens the note that belongs to the file under the cursor in the Notes tab, made if there is none, ready to type; `Esc` leaves the editor, then the tab |
| `Alt`+`F5`         | Pack the tagged rows (else the cursor row) into a new archive in the other panel's folder; asks for the name (ends in `.zip`, `.tar`, `.tar.gz`, `.tgz`, `.tar.zst`, `.tzst` or `.7z`) |
| `F7`               | Create directory                        |
| `Shift`+`F4`       | New file: creates an empty file under the name asked for and opens it in the editor like `F4`; an existing name is never overwritten |
| `F8`               | Delete to the trash, after a confirmation |
| `Shift`+`F8`       | Delete permanently (`Enter` cancels; `Shift`+`F8` again confirms) |
| `Alt`+`F1` / `Alt`+`F2` | Drive menu for the left / right panel (`↑`/`↓`, `Home`/`End`, `Enter` goes, `Esc` closes; `Option` on macOS); below the drives come the favourite folders (`Enter` goes, `Del` (`⌫` on macOS) removes) |
| `Alt`+`←` / `Alt`+`→` (also `Cmd`+`[` / `Cmd`+`]` on macOS) | Back / forward in the active panel's folder history |
| `Ctrl`+`D` (`Cmd`+`D` on macOS) | Add the active panel's folder to the favourites (`remove_favourite` and `favourites` have no default key); the right-click menu has "Add to favourites" / "Remove from favourites" for the folder under the cursor |
| Right click / `Shift`+`F10` / `Option` tapped alone | Context menu at the pointer or the cursor row (`↑`/`↓`, `Home`/`End`, `Enter` runs, `Esc` closes; `Ctrl`+click also on a Mac) |
| Click a column title | Sort that panel by Name / Size / Modified; a second click reverses the order (▲ / ▼). `..` and folders stay on top |
| `Ctrl`+`F3` / `Ctrl`+`F5` / `Ctrl`+`F6` (macOS: `Option`+`Cmd`+`1` / `3` / `2`) | Sort the active panel by name / modification time / size; again reverses. macOS uses `Option`+`Cmd`+digit because the system takes `Ctrl`+`F`-keys and `Cmd`+digit opens the favourites |
| `Alt`+`F7` / `Cmd`+`Shift`+`F` (`Ctrl`+`Shift`+`F` on Linux and Windows) | Search below the directory of the active panel; pressed again, it moves to the next field. See [Search](#search) |
| `F1` / `Cmd`+`Shift`+`P` / `Ctrl`+`Shift`+`P` | Lab (command palette): lists the actions that work where you are, with their keys; type to filter, `↑`/`↓` move, `Enter` runs, `Esc` closes |
| `Cmd`+`P` / `Ctrl`+`P` | Quick Open: jump to a file by a few letters of its path. See [Quick Open](#quick-open) |
| `Cmd`+`Shift`+`D` / `Ctrl`+`Shift`+`D` | Opens Settings on the Read errors page (Hermes on): the files that could not be read, each with Show file and Process again. `Esc` closes the settings. See [Filing](#filing) |
| `Cmd`+`Shift`+`B` / `A` (`Ctrl`+`Shift` on Linux and Windows) | Opens Settings on the Sorting and the Reports page. See [Filing](#filing) |
| `Cmd`+`Shift`+`H` / `Ctrl`+`Shift`+`H` | Process again: runs the file under the cursor through the filing steps again |
| `Backspace`        | Go to parent directory                   |
| `Tab`              | Switch active panel                      |
| `F9`               | Switch language for this session (start: `lang`) |
| `F12`              | Monitor: CPU, memory, network, drives, sensors and the task list |
| `Cmd`+`K` / `Ctrl`+`K` | Keyboard shortcuts: every action with its keys. Type to search by name, or press a key to find what it does. `Enter` records a new key for the selected action, `←`/`→` pick one of its keys or the slot that adds one, `Del` (`⌫` on a Mac) removes the key, `Shift`+`Del` resets the action. A key another action holds is only taken after you confirm. Changes apply at once and are written to `[keys]` |
| `F10` / `Cmd`+`Q` / `Ctrl`+`Q` | Quit                                     |

On macOS every command is also in the menu bar (File, Edit, View, Go, Search, Hermes, Window,
Help), with the keys from the keymap. Only keys that cannot be typed into a text field are shown
there: those with `Cmd` or `Ctrl`, and the function keys. While a dialog is open everything in the menu except Quit is off, so
the keys reach the dialog. On Linux, and for now on Windows, the Lab (`F1`) is the menu.

## Search

Search: `Alt`+`F7` or `Cmd`+`Shift`+`F` (`Ctrl`+`Shift`+`F` on Linux and Windows) opens
the search in the active panel. It searches below that panel's directory, starts
as you type and stops a search still running when you type on. `Esc` brings the
panel back; the next search starts with the same fields.

- **Aa**, **ab** and **.\*** switch on case, whole words and regular
  expressions, also by keyboard: `Alt`+`C`, `Alt`+`W` and `Alt`+`R`, in the
  fields and in the results. On a Mac layout that types letters with `Option`
  plus `C`, `W` or `R` (Polish Pro: `ć`, for one), those letters cannot be
  typed into the search fields unless `search_case`, `search_whole_word` and
  `search_regex` are bound to other keys. `AltGr` on Windows and Linux is not
  affected.
- **Files** and **Exclude** take patterns separated by `;`. A pattern without
  `/` matches the name at any depth (`*.rs`), one with `/` the path below the
  search directory (`src/*.rs`). A trailing `/` means a directory with
  everything in it (`target/`). `*.*` is every file, dot or not.
- With no search text, **Files** alone lists the matching names.
- Hidden files are searched too; `.gitignore` is not read. Binary files and
  cloud files that are not downloaded are skipped, and the search stops after
  20,000 matching lines.
- The results are a list of files like the panel's, with **Name**, **Size**
  and **Modified**, and the folder below the search directory under each name.
  A search for text adds the first matching line under it, the match underlined,
  and how many more lines match (`+3`); the filter search puts the tags, the
  date and the amount there.
- `↑`/`↓`, `PgUp`/`PgDn` and `Home`/`End` move through the files. Typing goes to
  the search text, except `Space` and `*`, which tag (see below).
- `Enter` on a file shows it in the other panel. `F3` and `F4` view and edit it;
  for a text search the editor opens at the first match, see
  [Configuration](#configuration).
- `Insert` or `Space` tags the file under the cursor and moves to the next file,
  `Shift`+`↑`/`↓` tag and move either way, `*` tags all files found and
  `Ctrl`+`*` clears the tags. `F5`, `F6` and `F8` copy, move and delete the
  tagged files, else the file under the cursor.
- A right click on a file opens the context menu with **Show on the other
  side**, which opens the file's folder in the other panel with the cursor on
  the file.
- **Hits as list:** **← Open left** and **Open right →** show the found files as
  a list in a panel, one row per file with its folder below the name; both are
  disabled while nothing is found. The tab reads "Search result: …" and has a
  cross to close it; `Esc` goes back to the search with its fields. In the
  list, everything that works on files works (copy, move, pack, delete); the
  context menu adds **Show on the other side** and **Remove from list** (the
  file itself stays). Files with equal names from different folders are
  numbered when copied or packed (`invoice.pdf`, `invoice (2).pdf`), and the
  dialog lists them. Packing offers **Keep folders** to keep the folders below
  the search directory in the archive.

![The search with filters for documents](docs/screenshots/search-filters.png)

With [filing](#filing) on, and not on a server, the search has five filters
below the fields: **Tags**, **Kind**, **Year**, **Sender** and **Recipient**.
Filters only apply to documents ncrs has read. With a filter set, the search
lists the documents below the search directory that match, each with its tags,
date and amount and the piece of its text around the words. Filters apply
together, and the summary line adds the sum of the amounts when all of them
are in one currency. **Save as report** opens the Saved searches page
with the words and filters filled in, so the report only needs a name; a
report opened in the search shows **Update report** instead.

## Quick Open

Quick Open: `Cmd`+`P` (`Ctrl`+`P` on Linux and Windows) opens a box over the panels, as in
VS Code. Type letters of a file's path and the best matches are listed with the
matching characters highlighted: `cfgrs` finds `src/config.rs`. It lists the
files below the active panel's directory, hidden ones too and without following
links, up to 250,000 files (the status line says when it stopped there).
`↑`/`↓` pick a hit, `Enter` (or a click) shows its directory in the active panel
with the cursor on the file, and `Esc` closes the box. With filing on, a
**Documents** section below lists the documents ncrs has read whose text
contains what you typed.

## Drives on macOS

macOS guards network volumes (including macFUSE mounts such as Cryptomator), removable
volumes, iCloud Drive and cloud storage folders (`~/Library/CloudStorage`) with its privacy
settings. A refused read shows "macOS blocks access" in the status bar; clicking it opens
System Settings > Privacy & Security > Full Disk Access.

- Whose permission counts: `ncrs.app` started from the Finder or Dock asks for itself.
  Started from a terminal (`ncrs`, `cargo run`), the terminal app (Terminal, iTerm, ...)
  needs the grant, not ncrs.
- Full Disk Access covers all of these at once. Under Files & Folders macOS lists single
  switches (such as "Network Volumes") only once the app has asked.
- Restart the terminal after granting.
- `tccutil reset SystemPolicyNetworkVolumes dev.cosmicdrift.ncrs` resets an earlier
  "Don't Allow" for `ncrs.app`.

## SFTP servers

A server opens in a panel like any folder. Connect with "Connect to server…" (command
list, no key by default), pick a saved server in the drive menu (`Alt`+`F1`/`F2`), or
type `sftp://user@host[:port]/path` into the path field. A host alias from
`~/.ssh/config` works too, with its `HostName`, `User`, `Port` and `IdentityFile`.

- **Login.** A remembered password goes first, so refused keys do not use up the
  server's attempts. Then the ssh-agent and the key files, asking for the passphrase
  of an encrypted key. RSA key files are not read; an RSA key works through the
  ssh-agent.

- **Host keys.** The first time ncrs meets a server it shows the SHA256 fingerprint and
  asks before it sends the password. Confirmed keys go to `known_hosts` next to the
  index, never to `~/.ssh/known_hosts`, which ncrs only reads. The server is asked for
  the key type on record first. A key that differs from a recorded one, a key of
  another type than the one on record for that host and port, and a key marked
  `@revoked` are refused without a way to trust them. A `known_hosts` file that exists
  but cannot be read (permissions; in the App Store version, before the home folder is
  allowed) leaves an unknown server unchecked, and ncrs does not offer to trust it.
  Servers that offer only RSA host keys, and servers with keyboard-interactive login
  only, are not supported yet.
- **Passwords.** "Remember password in the keychain" keeps it in the system credential
  store, one entry per `user@host:port` (service `ncrs-sftp`, `ncrs-appstore-sftp` in the
  App Store build, which never touches the entries of an installed ncrs). It is never
  written to a file, and `sftp://user:password@host` is refused. A remembered password
  the server no longer accepts is removed from the keychain.
- **What works.** Browsing, `F3` (a temporary copy, removed when the panel leaves the
  server; on macOS and Linux readable by you only) and `F5` in both directions through
  the copy queue and the conflict dialog. Links are shown, but not copied: `F3` or `F5`
  on a link on the server (or a local link sent to a server) fails with a note, and links
  inside a folder are left out. Names with control or bidirectional characters are not
  listed and are refused when a copy meets one. A copy is written under a hidden
  `.ncrs-partial-…` name and renamed when complete; when the connection breaks during an
  upload, such a leftover can stay on the server and is safe to delete. Everything that would change something on a server, the command
  line, search and Quick Open say so instead of running. Not supported yet: moving,
  copying between servers, counting ahead, resuming.
- **Saved servers** are `[[servers]]` entries in `config.toml` (or the Accounts page of
  the settings tab, which also forgets the password of a removed one):

```toml
[[servers]]
name = "Work"          # optional; shown in the drive menu
host = "files.example.org"
port = 2222            # optional, default 22
user = "marc"
path = "/srv/files"    # optional start folder, absolute
```

A server is never written to `state.toml`: after a restart its panel is in the home
folder.

## Configuration

ncrs reads an optional TOML file. Every value in it can also be set in the
settings tab (`Cmd`+`,`, `Ctrl`+`,` on Linux and Windows): appearance and
colors, language, the viewer and editor, keyboard shortcuts and filing with
its AI provider. The tab writes only the changed lines and keeps comments and
order, refuses a value that would not load and shows why at its row. A file
with an error still opens the tab, which names the line and saves nothing
until it is fixed.

`version` is the version of the file format. Without it a file is version 1,
and every older version stays readable. A file from a newer ncrs is refused
with an error that names its version; ncrs never rewrites the file to migrate
it. The settings tab only changes the lines it writes. The state file
(`state.toml`) follows the same rule: one from a newer ncrs is left alone, and
ncrs starts with the defaults.

| System | Location |
|---|---|
| macOS | `~/.config/ncrs/config.toml` (`XDG_CONFIG_HOME` is ignored, so a start from the Dock and from a terminal read the same file) |
| Linux and other Unix | `$XDG_CONFIG_HOME/ncrs/config.toml` if set and absolute, else `~/.config/ncrs/config.toml` |
| Windows | `%APPDATA%\ncrs\config.toml` |

```toml
version = 1
# Start language: "en", "de", "en-futurama" or "de-futurama". The standard
# languages show plain names only; the Futurama variants add the names from the
# show next to them. F9 switches it for the running session only; the settings
# tab writes it to this file.
lang = "de"

[open]
# F3. Without {path} the file is added as the last argument.
view = ["open"]
# F4, and F3 on files that could run (scripts, apps): must be a text editor.
edit = ["open", "-t"]
# To open a search result at its line instead:
# edit = ["code", "--goto", "{path}:{line}"]
```

- The file is optional. Without it, or without a key, the system's own programs
  apply (the ones in the example are the macOS defaults).
- Unknown keys are errors, so a typo cannot go unnoticed. On any error the whole
  file is ignored: ncrs starts with the defaults and shows the file and line in
  the status bar until `Esc` dismisses it.
- A program is a name looked up in `PATH` or an absolute path, followed by its
  arguments. No shell is involved. A relative path such as `bin/edit` is
  rejected, because it would depend on where ncrs was started.
- An app started from the Dock or Finder has a minimal `PATH`: give Homebrew or
  VS Code command-line tools by absolute path, or use
  `["open", "-a", "Visual Studio Code"]`.
- `{path}` and `{line}` in an argument are replaced by the file and the line
  number. Without `{path}` the file is added as the last argument. `{line}` is
  the line of a search result, and `1` for `F3` and `F4` in a panel. A program
  without `{line}` opens a search result at the top: the macOS default
  `open -t` cannot go to a line, `code --goto {path}:{line}`,
  `subl {path}:{line}` and `zed {path}:{line}` can.

### Keys

`[keys]` rebinds actions. The keyboard shortcuts dialog (`Cmd`+`K`, `Ctrl`+`K`
on Linux and Windows) writes this section for you, only the lines of the actions
you changed, and keeps the rest of the file and its comments. Each entry names an
action and gives one key or a list of keys:

```toml
[keys]
# F11 copies, F5 does nothing any more.
copy = "F11"
# Several keys for one action.
quit = ["F10", "primary+q"]
# No key at all; the context menu still offers it.
delete_permanently = []
# A key that belongs to another action has to be freed there too:
# F3 and F4 swapped.
view = "F4"
edit = "F3"
```

- An entry replaces all keys of that action (at most 16); actions not listed keep theirs.
  The function key bar and the context menu show the keys in effect.
- A key is modifiers and a key name joined by `+`, case does not matter:
  `primary` (`Cmd` on macOS, `Ctrl` elsewhere), `ctrl`, `alt` (or `option`),
  `shift`, `cmd` (or `super`); `F1`–`F12`, `Enter`, `Tab`, `Backspace`, `Space`,
  `Insert`, `Delete`, `Home`, `End`, `PageUp`, `PageDown`, `Up`, `Down`, `Left`,
  `Right`, `plus` for `+`, or a single character such as `*` or `c`.
- One key, two actions in one area is an error, also when the other action only
  has the key by default: say what the other action gets instead, or `[]`. The
  panel and the search count apart. `search_case`, `search_whole_word`,
  `search_regex`, `open_hits_left` and `open_hits_right` work only in the
  search; `quit`, `search`, `view`, `edit`, `copy`, `move`, `delete`,
  `delete_permanently`, `abort_job`, `switch_language`, `switch_panel`, `next_tab`, `previous_tab` and the
  tag actions in both; the rest only in the panel. `primary+q` and `ctrl+q` are
  the same key on Linux and Windows, so a file can be fine on a Mac and
  conflict elsewhere. Keys that became defaults later give way to a binding of
  your own instead: `F2` (`hermes_chat`), `Shift+F2` (`command_line`), `Shift+F4` (`new_file`), the history
  keys (`history_back`, `history_forward`), `primary+d` (`add_favourite`),
  `primary+k` (`key_bindings`), `primary+c` (`copy_files`) and `primary+z`
  (`restore_last_deletion`). The action keeps its other keys and the command
  list.
- Not allowed: `Escape` (it closes dialogs and menus and stops jobs); letters and
  digits without `ctrl`, `alt`, `cmd` or `primary`, because they jump to a file
  name; `shift` with a character that is not a letter (`shift+8` arrives as `*`,
  write `*`).
- Fixed: the keys inside dialogs, menus, the name prompt and the path field
  (`Enter`, `Esc`, arrows, `Tab`), and the `Option` tap for the context menu.
  In the search `Enter`, the arrows, `PageUp`, `PageDown`, `Home` and `End`, also
  with `shift`, cannot be given to the three search options.
  In the path field only a `quit` key on an F-key, with `cmd`, or with `ctrl`
  but not `alt` gets through (`alt` and `AltGr` type characters there).
- `alt` (Option) with a letter follows the US key positions on a Mac, so on
  a German or French layout `alt+y` is the key labelled Z. A character bound
  without a modifier, such as `*`, no longer reaches type-ahead.

Actions: `quit`, `open`, `go_up`, `switch_panel`, `next_tab`, `previous_tab`,
`activate_left_panel`, `activate_right_panel`, `switch_language`,
`cursor_up`, `cursor_down`, `page_up`, `page_down`, `first`, `last`,
`toggle_tag`, `tag_up`, `tag_down`, `tag_all`, `clear_tags`, `view`, `edit`,
`copy`, `move`, `pack`, `mkdir`, `new_file`, `delete`, `delete_permanently`, `abort_job`,
`copy_path`, `copy_name`, `copy_files`, `paste`, `trash`, `restore_last_deletion`, `undo_rename` (no default key), `open_trash_in_finder`, `drive_menu_left`, `drive_menu_right`,
`history_back`, `history_forward`, `add_favourite`, `remove_favourite`, `favourites`,
`open_favourite_1` … `open_favourite_5`, `compare_folders` (no default key),
`sort_by_name`, `sort_by_modified`, `sort_by_size`, `compute_folder_sizes`, `context_menu`, `search`, `quick_open`, `command_line`, `command_palette`, `search_case`,
`search_whole_word`, `search_regex`, `open_hits_left`, `open_hits_right`, `filing_status`, `key_bindings`,
`settings`, `about`, `fetch_theme`, `download_ocr_models`, `download_ai_model`,
`grant_folder_access`, `connect_server`, `disconnect_server`,
`file_list_tags_toggle`, `file_list_tags_choose`, and for Hermes `rules`,
`saved_queries`, `hermes_process_again`, `hermes_file_once`, `watch_source`,
`add_target`, `hermes_exclude`, `hermes_inspect`. Their default keys are in [Keyboard shortcuts](#keyboard-shortcuts)
and, for the filing pages, in [Filing](#filing).

### Colors

`[theme]` picks a ready-made palette and changes single colors on top of it.
There are four: `dracula` is the default, the Dracula look; `cosmic` is a calm,
almost neutral dark grey with muted accents (the look of earlier versions);
`default` is the earlier dark teal look; `classic` is the classic blue look.

The `dracula` preset uses the colors of the
[Dracula theme](https://draculatheme.com), MIT License, Copyright (c)
Dracula Theme.

```toml
[theme]
# "dracula" (the default), "cosmic" (calm dark grey), "default" (the earlier
# dark teal look) or "classic" (the classic blue look).
preset = "classic"
# Then single roles, as "#rrggbb" or "#rgb".
directory = "#ffff55"
tagged = "#a50"
```

| Role | What it colors |
|---|---|
| `background` | The window around the panels and behind the function keys |
| `panel` | The file panels |
| `text` | File names and plain text, the function key digits |
| `dim_text` | Secondary text: inactive panel title, untagged star, greyed-out menu entries |
| `directory` | Directory names |
| `cursor` | The cursor row, the highlighted menu entry, the default button, the function key labels |
| `cursor_text` | Text on the cursor row, on the title bars and on the function key labels |
| `tagged` | Tagged rows, in both panels |
| `border` | The frame of the active panel, of dialogs and menus |
| `bar` | The title of the active panel |
| `bar_inactive` | Title and frame of the inactive panel |
| `status_bar` | The status bar |
| `dialog` | Dialogs |
| `menu` | The context menu |
| `accent` | Column titles, the path, dialog titles, tag stars, menu shortcuts |
| `success` | Confirmations in the status bar |
| `error` | Errors |

- Roles not listed keep the preset's colors; without `[theme]` the `dracula` preset applies.
  To keep an earlier look, write `[theme]` with `preset = "cosmic"` or `preset = "default"`.
  The order in the file does not matter, `preset` always applies first.
- An unknown role or preset and a color in another form (names, `#rrggbbaa`) are
  errors with the line, handled like any other config error.
- A color that makes text hard to read (text on `panel`, `status_bar`, `dialog`
  or `menu`, `error` and `success` on `status_bar`, directory names on `panel`,
  `cursor_text` on `cursor`, below 3:1) is
  applied anyway; the status bar says which pair and where, until `Esc`.
- Colors are read at start; restart ncrs after editing the file.

#### VS Code themes

`vscode` takes the colors from a VS Code color theme file. The installed
themes are JSON files at `~/.vscode/extensions/<publisher>.<name>-<version>/themes/*.json`,
on Windows at `%USERPROFILE%\.vscode\extensions\...`.

```toml
[theme]
vscode = "themes/my-theme.json"
# Single roles still win over the theme file.
cursor = "#335577"
```

- The path is relative to the folder of the config file, or starts with `~/`.
- The order is: the preset, then the theme file, then the roles written in
  `[theme]`. A role the file does not define keeps the preset's color.
- Only the `colors` object of the file counts, `tokenColors` and the rest are
  ignored. Comments and trailing commas are fine. Colors are `#rgb`, `#rgba`,
  `#rrggbb` or `#rrggbbaa`; a translucent color is mixed onto the color below
  it (the panel, or the cursor row for `cursor_text`). Any other value is
  skipped.
- `include` (a path relative to the theme file) reads one more file whose
  colors the including file overrides. The `include` of that file is not
  followed.
- If the file is missing, too big (over 1 MB), not valid JSON, has no `colors`
  object or includes itself, ncrs starts anyway with the preset and your roles,
  and the status bar names the file and the reason, until `Esc`.

For each role the first key present counts:

| Role | VS Code keys |
|---|---|
| `background` | `sideBar.background`, `editorGroupHeader.tabsBackground`, `editor.background` |
| `panel` | `editor.background` |
| `text` | `editor.foreground`, `foreground` |
| `dim_text` | `descriptionForeground`, `editorLineNumber.foreground` |
| `directory` | `terminal.ansiBrightWhite`, `editor.foreground` |
| `cursor` | `list.activeSelectionBackground` |
| `cursor_text` | `list.activeSelectionForeground` |
| `tagged` | `terminal.ansiMagenta`, `list.highlightForeground` |
| `border` | `focusBorder` |
| `bar` | `titleBar.activeBackground` |
| `bar_inactive` | `titleBar.inactiveBackground` |
| `status_bar` | `statusBar.background` |
| `dialog` | `editorWidget.background` |
| `menu` | `menu.background`, `editorWidget.background` |
| `accent` | `terminal.ansiYellow`, `textLink.foreground` |
| `success` | `terminal.ansiGreen` |
| `error` | `errorForeground`, `terminal.ansiRed` |

The text on the title bars is `titleBar.activeForeground`; without it, and when
the theme sets `bar`, it is `text` or `background`, whichever reads better on
`bar`. The text on tagged rows is chosen the same way when the theme sets `tagged`.

##### Fetch a theme from Open VSX

The Lab (command palette) has the entry "Fetch color theme…". It downloads a
color theme from [Open VSX](https://open-vsx.org) and switches it on at once.

- Type an extension ID such as `dracula-theme.theme-dracula`, a Marketplace
  link (`https://marketplace.visualstudio.com/items?itemName=<publisher>.<name>`)
  or an Open VSX link (`https://open-vsx.org/extension/<publisher>/<name>`), and
  press Enter. An extension with several themes asks which one.
- This feature goes onto the network only after you press Enter or Fetch. It
  talks to `open-vsx.org` (HTTPS) and to the download host Open VSX redirects
  to, `openvsx.eclipsecontent.org`, and to nothing else; for a link to a theme
  file it talks to the host in that link. All network use of ncrs is listed in
  [PRIVACY.md](PRIVACY.md).
- The files go to `themes/<publisher>.<name>/` next to the config file, together
  with the extension's license file, and `vscode` in `[theme]` points at the
  theme. The rest of the config file stays as written.
- The license named by Open VSX is shown while you choose and in the status bar
  after the installation. Check that it allows what you do with the theme.

### Update check

ncrs can tell you when a newer release exists. The check is on by default for a
download from the project's releases page, and off for a package-manager
install (apt, dnf, zypper, Homebrew), a development build and the App Store
version. It asks `api.github.com` for the newest release at most once every 24
hours, without a click, and sends only the usual connection data and
`ncrs/<version>`. The **Updates** page of the settings tab has the switch
(`check_for_updates` in the config file), shows the installed and the newest
version and the release notes, and can skip a version. A dot at the version in
the status bar marks a newer release. See [PRIVACY.md](PRIVACY.md).

### Filing

`[hermes]` switches Hermes on or off as a whole (see below). `[modules.filing]`
holds the filing: files from **sources** go into **targets** by **rules**. A rule
belongs to a target. If no rule matches, the file stays where it is.

```toml
[modules.filing]
# "gentle", "balanced", "full" or a number of workers.
load = "balanced"

[[modules.filing.targets]]
id = "main"
name = "Documents"
path = "~/Documents"

[[modules.filing.targets]]
id = "t2"
path = "~/Company"

[[modules.filing.sources]]
path = "~/Downloads"
include = "*.pdf;*.docx"
exclude = "draft*"
targets = ["main", "t2"]
when = "watch"
files = "move"
no_text = "ask"
several = "ask"
```

| Key of a source | Values | Left out |
| --- | --- | --- |
| `path` | folder, absolute or `~/…` | required |
| `include` | file name patterns, separated by `;` | every file |
| `exclude` | file name patterns, separated by `;` | nothing |
| `targets` | ids of targets | paused until it has one |
| `when` | `"once"` or `"watch"` | `"once"` |
| `files` | `"move"` or `"copy"` | `"move"` |
| `no_text` | `"ask"` or `"skip"`: a file in which no text was found | `"ask"` |
| `several` | `"ask"` or `"copy_to_all"`: several targets match | `"ask"` |

- A target has an `id` (the first one is `main`, then `t2`, `t3` …), a `path` and,
  if you like, a `name`; without one it goes by the name of its folder. ncrs
  never uses the id of a removed target again and notes the next one in
  `next_target`.
- A pattern without `/` matches the file name at any depth.
- `own_volume` in a source or a target is written by ncrs: whether the folder
  was a drive of its own when it was saved. ncrs never creates the folder of a
  target. While a drive or a folder is missing, the source waits.
- A watched source must not be a target or lie inside one. A source that is
  filed once may.
- A mistake in one entry (an unusable path, an unknown target, the same folder
  twice, a broken pattern) pauses this entry; the others keep working.
- `load` has the names `gentle`, `balanced` and `full`; Settings › Index
  shows them as "Gentle", "Balanced" and "Full" (up to 2 workers, up to 4, one
  per processor core). The Futurama variants add "By the book", "Business as
  usual" and "Grade 36" beside them.
- `[[modules.filing.locations]]` with `mode = "archive"` lists further folders
  that are only read into the index.

A config file from before 1.8.0 still loads. While it has neither sources nor
targets, ncrs reads them from the old `locations` (`mode`, `target`, `images`,
`continuous`, `transfer`); the first change to a source or a target writes them in
the new form and keeps the old file as `config.toml.before-1.8.0`. ncrs 1.7
and older cannot read the new keys. `default_pattern` is still accepted. A target taken
over this way waits until ncrs knows a document in it or you press "Confirm".

Filing is a beta. Every new version migrates the index and keeps its documents
(the index has a schema version and the migrations are tested), but the
behaviour, rules and screens of filing may still change before it leaves beta.
1.0 does not wait for it.

In the app the module is called Hermes (the config section is still `[modules.filing]`).
Sources, targets and rules are set up in Settings › Sorting.

The Futurama variants (`lang = "en-futurama"` and `"de-futurama"`) show the
names from the show beside the plain ones:

| Plain name (English / German) | Futurama variants add (English / German) |
| --- | --- |
| Hermes / Hermes | Hermes / Hermes |
| Activity / Aktivität | Inspection / Inspektion |
| Rules / Regeln | Bureaucratic Regulations / Bürokratische Vorschriften |
| Gentle / Schonend (`gentle`) | By the book / Dienst nach Vorschrift |
| Balanced / Ausgewogen (`balanced`) | Business as usual / Normalbetrieb |
| Full / Volle Last (`full`) | Grade 36 / Grad 36 |

**Where things are.** Settings › Index holds what ncrs reads, text recognition,
your own names, the protection of the index and its state. Settings › AI holds
the Hermes switch, the one AI model and how long chats stay. Settings › Sorting
(`rules`, `Cmd`+`Shift`+`B`) holds the sources, the targets with their rules and
the history. Settings › Activity shows what Hermes does now and the last runs.
Three more pages are in the same list: Tags (`file_list_tags_choose`), Reports
(`saved_queries`, `Cmd`+`Shift`+`A`) and Read errors (`filing_status`,
`Cmd`+`Shift`+`D`). Every command opens Settings on its page; `Esc` closes an
open dialog first and the settings after that. Single values are saved at once,
several fields sit in a small dialog with Save and Cancel.

![Settings › Sorting](docs/screenshots/filing.png)

In the context menu of a folder, "File…" (`hermes_file_once`) files it once,
"Watch as source…" (`watch_source`) makes it a source and "Set up as target…"
(`add_target`) a target. None of the three has a default key.

**Rules.** The rules of a target are checked from top to bottom and the first that
matches applies. A rule has conditions (tag, word, address of the sender, IBAN,
tax id, folder), a pattern for the place (`Invoices/{year}/{date}_{sender}`) and
tags it sets. The dialog of a rule shows which files it would match. A pattern is filled
completely or not at all: when a value it needs is missing, such as the date,
the file stays. Values a model read never decide which rule
matches. They are used only in the file name, never in a folder, and only when the
model is sure. Removing a target deletes its rules; the files stay.

**Filing a folder once.** "File…" asks for the targets and what to leave out;
"Show plan" opens the tab "Sorting · *folder*" with the source on the
left and the targets as a tree on the right. Nothing is moved or copied
before you press "Copy N" or "Move N". What is known
already is shown at once, the rest after it has been read. Each file shows the
rule and the place, or why it stays: no rule matches, no text was found, a value
is missing, the name is taken, or it is already there. `F2` renames a file, `F6`
picks another folder inside a target of the source, `F8` leaves the file where it is.
`Enter` files the way the source is set, `Shift`+`Enter` the other way.
"Move duplicates in the source to the trash" takes the files that are already in
a target. A file that goes to more than one target is copied, and the original
stays.

**Watched sources.** A source set to "Watch" files new files on its own when one
target matches. Files that are in the folder already when
you switch it on stay; they appear only in the plan of "File…". A file that fits no rule
stays where it is.

**Questions.** A file of a watched source becomes a question in two cases: no text was
found in it, or several targets match. Both can be turned off at the source (skip, or copy to
all). The status bar counts the open questions and opens them; so does the
button at the source. An answer files the file right away or leaves it where it is. "Assign file…"
picks its folder by hand. In a plan, a file that matches several targets is asked about
the same way.

**Undo.** The history in Settings › Sorting lists the runs, each with its undo. A
file that changed since or whose old place is taken is left where it is, and
ncrs says how many. Files of a run that was undone are not filed again on their own.

**Suggestions.** "Hermes: suggest a scheme" drafts the rules of a target that has
none, "Hermes: suggest rules" adds some for the folders no rule covers,
and "Hermes: suggest a rule" in the plan drafts one rule for that file.
They come from the files that are in the target already. Nothing is saved before
you take them, and a suggestion moves no file. Without a model
they come from the folders and files alone.

**Chat.** Open a folder in the chat (`F2`) and Hermes shows how it is ordered as
levels: fixed folder names, the year, and how the files are named
(`Work/Salary/{year}/{date}_{kind}`). Change a level in a sentence ("date first
in the file name"). "Suggest rules…" opens the dialog of the suggestions. The chat
files nothing; it can put back the last run. Hermes keeps
its chats on disk and lists them by Today, Yesterday and Earlier; marked chats
can be deleted, and Settings › AI can remove chats after 30 or 90 days. The window
stays responsive while the built-in model works: the model waits while you type
or move the mouse.

**On/off.** One switch for all of Hermes: "Hermes" (On | Off) at the top of
Settings › AI. A file without the key has it on. Off, no source is watched and no
model is called (reading documents, chat, name suggestions, suggesting rules). Files from
before this key keep their old `[modules.filing] enabled`, which is read once
when `[hermes] enabled` is missing; ncrs writes only `[hermes] enabled`. An old `[modules.filing.ai] enabled = false` without a `[hermes]` key still means Hermes is off, even with `[modules.filing] enabled = true`; once the switch has been used, `[hermes] enabled` decides.

**AI.** Documents the rules cannot read can be handed to a small language
model. The switch above decides whether Hermes calls any model at all (reading documents, the
chat, name suggestions, suggesting rules); off, no model is called, whatever is
set up below:

```toml
[hermes]
enabled = true

[modules.filing.ai]
# "local" (default) runs a model on this machine; "http" talks to a server.
provider = "local"
# local only: threads for the model, 1 or more; left out, ncrs picks.
threads = 4

# provider = "http" needs both:
# endpoint = "http://localhost:8080"
# model = "qwen3"
```

- `local` uses Qwen3.5 4B (Apache-2.0), one file of about 2.7 GB that is not
  part of ncrs. When it is missing, the Hermes chat (`F2`) offers to download it;
  the card shows host, file, size, checksum and folder first, and nothing
  is fetched before you press the button. The command palette entry "Download
  AI model…" (`download_ai_model` in `[keys]`, no key by default) opens the card
  at any time. An interrupted download continues where it stopped, and the file
  is checked against its size and checksum before it is used. On Windows and
  x86_64 Linux the model runs on a Vulkan GPU if a driver is present and on the
  CPU otherwise; macOS uses Metal and aarch64 Linux the CPU. The row "Model on
  this computer" in Settings › AI says which ("runs on" the GPU's name or CPU).
- `http` sends text to an OpenAI-compatible server at `endpoint`: one on this
  machine, or OpenAI, OpenRouter, Anthropic and the like. `endpoint` and `model`
  are required and `threads` is not allowed. Plain `http://` is only allowed
  on this machine (`localhost`, `127.0.0.1` or `::1`), and redirects are not
  followed. Without a consent given for that server, no document is sent; "Test
  connection" does ask the server for its model list, with the key, when you press it.
- Settings › AI sets it up: "Where does the model run?" with "This computer" or
  "Own server". For the own server the page has the address, the key (kept in
  the keychain, never in the file), the model, which "Test connection" can fill
  from the server's model list, and the buttons that test and save. A server saved
  here is used right away. For a server off this machine the page lists what
  goes out (document text, chat, rule samples, file names for batch rename) under
  "What goes to the server", and no document is sent until you press "Allow" for
  that server; the approval holds for that one server only.

  ![Settings › AI with an own server](docs/screenshots/own-server.png)
- Settings › Usage counts the requests and tokens sent to the own server, with
  the tokens per day and the cost where the server reports a price.
- Settings › AI shows the state of the model in the row "Model on this computer"
  or, for an own server, in the row "Connection". When the own server fails, that
  row says why.

**Recognition baseline.** How often the filing reads a field right is measured
against a synthetic corpus: 26 documents (invoices, contracts, letters, tax
notices; German and English) of fictitious companies, in
`crates/ncrs-intake/tests/fixtures/recognition`, each with the expected sender,
kind, date, number and amount. It includes the cases that are hard
to match: a sender in its long and its short form, a keyword inside
another word, two companies on one letter, and documents no rule covers. The
run plans every document against a fixed set of rules (word conditions, a
regex for German compounds such as "Mietvertrag", and the IBAN for the first
one), as the rules step does for a new document, and prints hits, wrong values and missing values per field.
Before planning, the sender is detected from the text without an AI: from an
identifier a stored alias knows (IBAN, tax id, e-mail or web domain), else
from the letterhead or the footer. ncrs does not offer to confirm new aliases;
the run stores three: the IBAN of Nordlicht Energie and the short names
"Kranich" and "Pixelwerk".
It is opt-in and not part of the normal `cargo test`:

```sh
cargo test -p ncrs-intake --lib recognition -- --ignored --nocapture
# needs the AI model (scripts/fetch-ai-model.sh target/ai-models):
cargo test -p ncrs-ai --features llama recognition_measured_against_the_model -- --ignored --nocapture
```

**Rules only; the AI run was not measured because the model is not available
locally.** The sender comes from the detection above, so it is found for every
document of the corpus; the short-name cases rely on those three stored
aliases. A document without the field (a letter has no amount)
counts as a hit when nothing is found for it.

| Field | Hits of 26 | Hit rate |
| --- | --- | --- |
| sender | 26 | 100% |
| kind | 24 | 92% |
| date | 22 | 84% |
| number | 21 | 80% |
| amount | 22 | 84% |

Planned: 19. No rule: 3. Unconfirmed rule: 1. A field missing: 3 (date 1,
amount 2). Wrong assignments (a rule chosen, but the kind not the expected
one): 0. The rules are checked from top to bottom and the first that matches
files the document; negated conditions keep the rules apart all the same: the general invoice rule excludes the IBAN of
the energy supplier, the contract rule excludes invoices, the letter rule
excludes cancellations.

**The AI only fills what the rules leave open.** It is asked for empty fields
only, and a value it returns for a field the rules already filled is ignored,
value and origin both. An answer below the threshold (`CONFIDENT`, 0.8) is not
stored and the document goes to review. The same measurement run with the model
(Qwen3 0.6B) asked the AI about 6 of the 26 documents and played its answers
back at several thresholds:

| Threshold | AI values right | AI values wrong | Review documents |
| --- | --- | --- | --- |
| 0.5 to 0.95 (all the same) | 6 | 5 | 6 |

The threshold could not be tuned on this corpus: the model reported a
confidence of 1.0 for 11 answers, 5 of them wrong, and 0.0 for 4 (one of them
right), so every threshold between 0.5 and 0.95 lets the same values through. 0.8 stays as a starting point, but it does not
separate right from wrong answers for this model. Until a model reports a
confidence that tracks its errors, the wrong values it adds are caught only by
the review step, not by the threshold. This is 26 synthetic documents and a
0.6B model; the numbers show the method, not what a larger model or real
documents would give.

#### Own document kinds

ncrs knows the kinds below. Each kind has an ID, one word per language and
some more words that mean the same. The index stores the ID. Fields, tags and a
`{kind}` folder show the word of the interface language, so a German interface
files an invoice under `Rechnung`. A heading line, a tag in a rule, the search
and the reports accept the ID and every word of a kind as the same kind.

| ID | English | German | Further words |
| --- | --- | --- | --- |
| `invoice` | Invoice | Rechnung | |
| `credit_note` | Credit note | Gutschrift | |
| `reminder` | Reminder | Mahnung | Zahlungserinnerung |
| `contract` | Contract | Vertrag | |
| `notice` | Notice | Bescheid | |
| `receipt` | Receipt | Beleg | Quittung |
| `letter` | Letter | Brief | |
| `insurance` | Insurance | Versicherung | |
| `quote` | Quote | Angebot | |
| `delivery_note` | Delivery note | Lieferschein | |
| `termination` | Termination | Kündigung | |

You can add to the list in `config.toml` with `[[kinds]]` entries. ncrs writes
no default config, so add them by hand:

```toml
[[kinds]]
id = "payslip"                  # a new kind
de = "Lohnabrechnung"
en = "Payslip"
words = ["Gehaltsabrechnung", "Entgeltabrechnung"]

[[kinds]]
id = "invoice"                  # an existing ID: adds words
words = ["Honorarnote"]
```

An existing ID keeps its words and takes the new ones; `de` and `en` replace
the word it is shown as, and the old word keeps working as a synonym. A new ID
is a new kind; if only `de` or `en` is given, the other language shows the same
word, and without both the ID is shown. A document with the heading
"Gehaltsabrechnung" is then a payslip, and a rule "tag has lohnabrechnung" finds
it. A heading ending in "bescheid" is still a notice.

An entry without an ID, and a word that already names another kind, are left
out; the status line names each of them and the rest of the config stays in
use. The kinds load at start and again when the config is reloaded; filing
that is already running keeps the old list until ncrs restarts.

### Remembered state

ncrs remembers both panels' folders, sort and cursor row, the active panel and
the window size in `state.toml`, next to `index.db`
(`~/Library/Application Support/ncrs` on macOS, `$XDG_DATA_HOME/ncrs` or `~/.local/share/ncrs` on Linux,
`%APPDATA%\ncrs` on Windows, `data` in portable mode). ncrs writes it when it
quits and shortly after a change; `config.toml` is never written for this. A
folder that is gone opens its nearest existing parent (with the cursor on the
first row); so does a cursor entry that is gone. Each panel's back and
forward history (50 steps) and the favourites are kept too. A missing file
means the defaults, and you can delete it to start fresh (the favourites go
with it). A file that does not parse is kept as `state.toml.broken` and ncrs starts
with the defaults.

### Portable mode

If a folder named `data` sits next to the ncrs executable, ncrs is portable:
`data/config.toml`, `data/index.db` and `data/state.toml` are used instead of
the locations above. Inside a macOS `.app` bundle the folder is
ignored. The Windows release has two ZIPs: `ncrs-x86_64-pc-windows-msvc.zip` uses
`%APPDATA%\ncrs`, `ncrs-x86_64-pc-windows-msvc-portable.zip` ships with the
`data` folder. Delete the folder to use `%APPDATA%\ncrs` again.

The key of an encrypted index stays in the operating system's credential store
(on Windows the Credential Manager), under an entry of its own per data folder,
so portable copies and an installed ncrs do not overwrite each other's key. The
entry is named by a random ID in `data/key-id`, which ncrs creates when it first
stores a key. Moving the folder or a different drive letter changes nothing; on
another computer the index needs the recovery key. Copies of the folder share
the entry. If `key-id` gets damaged, delete the file; ncrs then asks for the
recovery key.

To make an existing installation portable, copy `%APPDATA%\ncrs\config.toml`
to `data\`.

## What ncrs encrypts

This applies to the filing module (`[hermes] enabled`, on unless set to `false`). With the
module off, ncrs opens and creates no index.

ncrs is a file manager with a convenience index for your documents. It is not a
high-security application, and it does not try to be one.

**Encrypted:** the index, `index.db` in the data directory
(`~/Library/Application Support/ncrs` on macOS, `$XDG_DATA_HOME/ncrs` or
`~/.local/share/ncrs` on Linux, `%APPDATA%\ncrs` on Windows). It is a SQLCipher
database (AES-256). The key is kept in the operating system's credential store
(Keychain, Credential Manager or Secret Service). When the index is created,
ncrs shows your master key once, the same key ncrs later asks for as the
recovery key. You need it if the credential store loses the
key, for example on a new machine or after a reinstall. Without it the index
cannot be read again.

**Encrypted when you choose it:** notes you lock (AES-256-GCM, `.md.enc` files in
the notes folder). Their key is kept in the same credential store, with its own
recovery key.

**Not encrypted:**

- The filed documents. PDFs and images stay as they are, in their folders.
- The config file.
- An index you chose to create unencrypted. ncrs asks at the first start of the
  module; "encrypted" is preselected.

**Why the index matters:** it holds the full text of all your documents in one
file. Keep that in mind for backups and cloud sync.

**Encrypted drives:** ncrs does not detect whether a folder lies on an encrypted
drive, such as a mounted Cryptomator vault. Add folders from such a drive only
to an encrypted index. With an unencrypted index, their text would end up in
plain form in a file outside the vault.

**Warnings at start:**

- *Recovery key needed.* The index is encrypted, but the credential store has no
  key for it. Enter the recovery key, and ncrs saves the key again.
- *Stored key does not open the index.* ncrs replaces the stored key only after
  you confirm it and the recovery key you enter has opened the index.
- *Index file is unencrypted although a key is stored.* The file may have been
  swapped for an unencrypted one. Nothing is taken in until you confirm. The
  confirmation lasts for the running session, and the stored key is never
  removed.

## Graphics backend

The renderer is chosen by cargo features, not in code — `src/main.rs` contains no
renderer reference at all, which makes it easy to change by accident. Three
configurations:

| Build | Backend | Use it when |
|---|---|---|
| `cargo run` (default, `gpu-with-fallback`) | wgpu, falling back to tiny-skia | **Default and releases.** Fast where a GPU exists, still starts where it does not. |
| `--no-default-features --features gpu-rendering` | wgpu, GPU | Desktop only. Needs Vulkan/Metal/DX11, no software fallback. |
| `--no-default-features --features software-rendering` | tiny-skia, software | Machines without a GPU, to rule the GPU out. Measured: visibly laggy on a high-resolution display. |

Measured on a high-resolution display: software rendering took about a second to move the
highlighted row; the fallback build was immediate. That is why the fallback build is the
default, and release builds pass `--features gpu-with-fallback` explicitly as well.
`--features` adds to the default set, so the single-backend builds need
`--no-default-features`.

A debug build prints the backend at startup, and `src/backend.rs` holds the test
that pins it to the build configuration.

```bash
cargo build --features gpu-with-fallback --release
```

The repository is a Cargo workspace (`ncrs` plus the crates under `crates/`); CI runs the whole workspace, locally test the crate you changed.

## Tests

```bash
cargo test -p <crate>                            # the crate you changed; CI runs the whole workspace
cargo test -p <crate> --no-default-features --features software-rendering   # where the crate has the feature
```

The snapshot tests render with tiny-skia in every build, because their references are
tiny-skia images; `.cargo/config.toml` sets `ICED_TEST_BACKEND` for that.

Three layers, and they cover different things:

| Layer | What it covers | Where |
|---|---|---|
| Filesystem, state, routing, selection | what the app *decides* | `crates/ncrs-fs/`, `crates/ncrs-ops/`, `crates/ncrs-core/src/selection.rs`, `src/app/` |
| UI, headless | what the user *sees* — clicks, rendering, layout | `src/ui_tests/` and the `view` tests of each feature crate, via `iced_test` |
| Snapshots | the images themselves | `tests/snapshots/` of the crate that renders them (`crates/<crate>/tests/snapshots/`) — **macOS only in CI** |

The snapshot tests run only where the reference images were produced. Font
rasterisation differs per operating system, so a macOS reference does not match
Windows output; the tests are skipped elsewhere rather than compared against a
reference that cannot hold.

The UI layer is [iced's own harness](https://docs.rs/iced_test): `Simulator` renders a
view headless and can click, type, tap keys and snapshot it. References in
`tests/snapshots/` are written on the first run and compared afterwards, so a layout
change shows up as a failing image.

Two limits of iced 0.14 worth knowing: `iced_selector` finds widgets by `widget::Id`, and
`Button` has no `id` method — so buttons are addressed by the position the layout reports
for them. And `Snapshot` offers no bytes, only a comparison against a file.

## Performance

One ignored test measures loading a large directory, moving through it,
searching it and copying it, and prints two Markdown tables you can paste into
an issue:

```bash
cargo test --release --bin ncrs perf_numbers -- --ignored --nocapture
```

It creates directories of 1,000, 10,000 and 100,000 entries (one in twenty a
directory, files up to 4 KiB, a marker word in every thousandth file), reads
each through the same code a panel uses, and drives the app with the same
messages a key press sends. The key columns are the mean of 1,000 presses, the
others the median of seven runs, warm page cache; the copy is one run. Apple
M4 Pro, 48 GB, macOS 26.6.2:

| Entries | Open directory | Sort by name / size / date | Hand to panel | Build view (top / end) | ↓ + view | PgDn + view | End + view |
|---:|---:|---:|---:|---:|---:|---:|---:|
| 1,000 | 1.59 ms | 34 µs / 29 µs / 27 µs | 14 µs | 41 µs / 34 µs | 36 µs | 36 µs | 35 µs |
| 10,000 | 24.9 ms | 0.31 ms / 0.49 ms / 0.30 ms | 0.14 ms | 34 µs / 35 µs | 35 µs | 35 µs | 35 µs |
| 100,000 | 251 ms | 3.2 ms / 7.5 ms / 3.0 ms | 1.5 ms | 34 µs / 35 µs | 35 µs | 35 µs | 35 µs |

| Entries | Search by name | Search by content | Copy folder (one run) | Tag all + view | F5 with all tagged + view |
|---:|---:|---:|---:|---:|---:|
| 1,000 | 3.5 ms (50 hits) | 13 ms (1 hit) | 84 ms | 0.10 ms | 0.14 ms |
| 10,000 | 12 ms (500 hits) | 141 ms (10 hits) | 0.98 s | 0.82 ms | 1.0 ms |
| 100,000 | 94 ms (5,000 hits) | 4.6 s (100 hits) | 10.5 s | 10 ms | 11 ms |

What the columns are, and what they leave out:

- **Open directory** is `readdir`, one `stat` per entry and the sort by name, on
  tokio's blocking pool. The `stat` calls are nearly all of it. The UI stays
  responsive meanwhile: the panel keeps the old listing, marked as loading,
  until the new one arrives.
- **Hand to panel** is what happens when the listing arrives: tags kept,
  cursor placed, and the previous listing released.
- **Build view** and the key columns are the widget tree `view` returns,
  rebuilt on every key press. Only the visible rows are built, so the cost
  does not grow with the directory. Rasterising that tree on the GPU or CPU
  happens afterwards in iced and is **not** in these numbers; see
  [Graphics backend](#graphics-backend) for what that costs in practice.
- **Search by name** is the search dialog's walk with a pattern that matches
  one file in twenty (`*05.txt;*25.txt;…`), from compiling the query to the
  finished event, on the blocking pool.
- **Search by content** is the same walk looking for a word that is in every
  thousandth file, so every file is opened and read.
- **Copy folder** is `transfer` of the whole folder to a new folder on the
  same disk, one run, on a blocking thread. **Tag all + view** and **F5 with
  all tagged + view** run on the UI thread: tagging every entry, and building
  the copy dialog for them, each followed by the next `view`. The scan and the
  conflict count the dialog starts run on the blocking pool and are not in it.

Known limits at 100,000 files:

- Copying is bound by the disk and the filesystem, one file after the other
  (about 0.1 ms per file here); a cold cache or a network drive makes it slower.
- Searching by content reads every file, so it takes seconds and scales with the
  amount of data, not the number of names; a search by name does not read files.
- A cold cache, a network drive or a slow disk change **Open directory** and
  the searches, and nothing the UI thread does.
- Nothing on the UI thread takes more than about 11 ms at 100,000 entries;
  tagging everything and opening the copy dialog are the largest.

## Build & run

Requirements: Rust 1.98 (pinned in `rust-toolchain.toml`) via [rustup](https://rustup.rs).

```bash
cargo run            # debug build
cargo run --release  # optimized build
cargo test -p ncrs-fs   # unit tests of one crate; the full suite runs in CI
```

**Linux** additionally needs the usual windowing/font dev packages, e.g. on Debian/Ubuntu:

```bash
sudo apt install pkg-config libxkbcommon-dev libwayland-dev libx11-dev libfontconfig1-dev cmake libclang-dev
```

The default build compiles llama.cpp for the built-in AI model, so it needs
[cmake](https://cmake.org), a C++17 compiler and clang (libclang, for the
bindings) on every system: Xcode's command line tools and `brew install cmake` on
macOS, Visual Studio's C++ tools, LLVM and cmake on Windows. A build without the
model needs none of them: `cargo build --no-default-features --features gpu-with-fallback`.
On Windows and x86_64 Linux llama.cpp is built with Vulkan: Linux also needs
`libvulkan-dev glslc spirv-headers`, Windows the Vulkan SDK, Ninja and the MSVC
environment with `CMAKE_GENERATOR=Ninja`.

## Architecture

Every feature is its own crate under `crates/`, in nested Elm architecture: its own
`State`, `Message`, `update` and `view`. Only `update` changes state; views are pure
functions of state. The `ncrs` crate (`src/`) wires the features together: window,
menu, title and status bar, and the routing of messages. The rules for where code
goes are in [CLAUDE.md](CLAUDE.md) and [CONTRIBUTING.md](CONTRIBUTING.md).

| Layer | Crates |
| --- | --- |
| Feature crates (state, messages, `update`, `view`) | `ncrs-files` (panels), `ncrs-ops` (copy, move, delete dialogs), `ncrs-search`, `ncrs-palette` (command line, Quick Open, command list), `ncrs-compare`, `ncrs-viewer`, `ncrs-notes`, `ncrs-monitor` (System page), `ncrs-settings`, `ncrs-updates`, `ncrs-remote` (SFTP connect), `ncrs-hermes-ui`, `ncrs-hermes-chat`, `ncrs-filing-view` |
| UI kit | `ncrs-ui-kit`: colors, spacing, theme, frame, menus and widgets, generic over the message type |
| Core | `ncrs-core`: plain data types several features share; `ncrs-i18n`: translated strings with translator context; `ncrs-config`: the config file |
| Backend (no UI) | `ncrs-fs` (filesystem, SFTP, trash), `ncrs-jobs`, `ncrs-index` (encrypted index), `ncrs-intake`, `ncrs-pipeline`, `ncrs-filing`, `ncrs-ai`, `ncrs-ocr-vision` (macOS), `ncrs-sandbox` (App Store build), `ncrs-priority`, `ncrs-console` |

Feature crates depend on the kit, the core and the backend crates, never on each
other; the crate docs (`//!` at the top of each `lib.rs`) say what each one owns.

## Localization

`strings.json` in the repository root is the **source of truth**. Per string it holds the
stable key, the English text, the German text and a `context` field: where the string
appears and what it means, written for someone working from that file alone — because
"Open" as a button label, as a menu entry and inside an error message are three
different strings.

`crates/ncrs-i18n/build.rs` generates the Rust modules from it, so text and context cannot drift apart.
It fails the build when a string has no usable context or is missing a translation.

```bash
# every string with its context and both translations, for a translator
cargo test -p ncrs-i18n dump -- --nocapture
```

Adding or changing a string:

1. Edit `strings.json`. `cargo build` regenerates the modules.
2. A new key becomes a `Msg` variant, so every call site that should use it is a
   compile error until updated.

Adding a language:

1. Add the language to `strings.json` and to `build.rs`'s language list.
2. Add the variant to `Language` and its lookup in `crates/ncrs-i18n/src/lib.rs`, with its config
   code in `Language::code()` and an entry in `Language::ALL`; the compiler does not check
   `ALL`, and a language missing there cannot be set with `lang`. A key ending in `.theme`
   in `strings.json` is a Futurama name: it becomes a `FuturamaName`, not a `Msg`, and only
   the `*Futurama` variants of a language return it from `Language::futurama_name`.
3. `cargo test -p ncrs-i18n` and the tests of the crate you changed — placeholder mismatches and untranslated copies fail the build, not the
   UI. `<DIR>` and `<UP>` are deliberately never translated.

`<DIR>` and `<UP>` are deliberately never translated: they are a classic dual-panel
convention, and the tests enforce it.

## Tech notes

- The compiler is pinned in `rust-toolchain.toml`, and that pin only takes effect
  under **rustup**. A Homebrew-installed Rust ignores the file, so a local
  `cargo test` can run a different compiler than CI. `thiserror` and `softbuffer`,
  both pulled in by iced, have each broken the build on a brand-new stable.

## License

MIT

Release archives and the macOS app include `THIRD_PARTY_LICENSES.html` with the
licenses of the dependencies, the embedded Fira Sans font and the Lucide icons. The About dialog
(macOS app menu, or "About ncrs" in the `F1` command list) opens it. To generate it
locally: `cargo install cargo-about --locked --features cli && cargo about generate about.hbs -o THIRD_PARTY_LICENSES.html`

No dependency may be under GPL, LGPL or AGPL, because those licenses rule out
the Mac App Store; `deny.toml` explains how `cargo deny` enforces it.

| Shipped or fetched | License | Where its text is |
| --- | --- | --- |
| pdfium, the PDF library next to the binary ([pdfium-binaries](https://github.com/bblanchon/pdfium-binaries) build) | BSD-3-Clause; the build itself MIT; bundled components such as FreeType, ICU, libjpeg-turbo and zlib under their own permissive licenses | `licenses/pdfium/` in the archive, `Contents/Resources/licenses/pdfium/` in the macOS app |
| DejaVu Sans Mono (regular and bold), embedded in the program file on Windows and Linux | Bitstream Vera license with public-domain changes (free to embed and redistribute) | `assets/fonts/LICENSE-DejaVu`, and in the license notice (`about.hbs`) |
| OCR models (`text-detection.onnx`, `text-recognition.onnx`), downloaded only after asking, on Windows and Linux | CC-BY-SA-4.0 ([ocrs-models](https://github.com/robertknight/ocrs-models), trained on HierText) | not shipped; fetched from `ocrs-models.s3-accelerate.amazonaws.com` (Amazon S3) |
| Local AI model `Qwen3.5-4B-Q4_K_M.gguf`, downloaded only after asking | Apache-2.0 ([unsloth/Qwen3.5-4B-GGUF](https://huggingface.co/unsloth/Qwen3.5-4B-GGUF), quantized from Qwen/Qwen3.5-4B) | not shipped; fetched from Hugging Face |

## Contributing, security, changes

- [CONTRIBUTING.md](CONTRIBUTING.md) — the rules the code follows, and how to
  verify a change
- [CHANGELOG.md](CHANGELOG.md) — what each release does, and what it does not
- [SECURITY.md](SECURITY.md) — how to report a vulnerability privately, and what
  ncrs touches
- [PRIVACY.md](PRIVACY.md) — what ncrs sends over the network and what it stores
