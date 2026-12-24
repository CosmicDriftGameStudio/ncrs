# Changelog

All notable changes to this project are documented here. The format follows
[Keep a Changelog](https://keepachangelog.com/en/1.1.0/), and releases follow
[Semantic Versioning](https://semver.org/spec/v2.0.0.html).

## [2.1.0] — 2026-12-24

### Added

- Monitor (`F12`): the page is new. It shows processor, memory, network, drives,
  graphics and temperature as graphs over the last 10 minutes, hour or day, also for
  the time before you opened it. The record is kept in memory and never written to
  the drive; a switch in the settings turns it off.
- Monitor: click a graph or press `←` and `→` to go back in time. Every value and the
  list then show that moment. `P` jumps to the peak before.
- Monitor: one sentence at the top says what slows the computer down, since when, and
  which program it is; while you copy, it says which drive holds the copy up.
- Monitor: the list sums up the processes of a program. `G` switches to a tree and to
  all processes. It sorts by what a program uses, by the memory it gained and by what
  it reads and writes, and each row carries its own small graph.
- Monitor: what waits for a processor core hangs under the graph of the processor, so a
  high load beside a moderate processor use explains itself.
- Monitor: ended processes that nobody collected are counted at the program that left
  them behind.
- Monitor: now and then a word or a small figure shows in the graphs. A switch in the
  settings turns that off.

### Changed

- Monitor: ending a program names everything that ends with it and starts on "Cancel".
- Every page answers the same keys: `↑` and `↓` walk the list, `Space` marks, `←` and
  `→` fold, `/` goes to the filter, a tap on `⌥` opens the menu of the row, `Tab` reaches
  every area and every divider, and `Esc` goes back one step at a time. This now holds
  wherever a page has these things: Git, Space, Mail, Notes, Monitor, filing, search, the
  comparison and the settings.
- Every page names in the status bar the keys that work right now, and an empty list
  says why it is empty.
- Every question starts on "Cancel" when undo cannot bring something back, and `Tab`,
  `←` and `→` change the button.
- Every question shows `↵` on the button that `Enter` presses.
- Mail: the list has a filter (`/`) that says how many of the loaded mails fit. `Space`
  marks without stepping on. Beside the count stands the key of the search that finds
  older mails.
- Mail read big: `↑` and `↓` scroll the text and go on from its end to the earlier mails
  of the sender.
- Settings: the menu of a rule can remove it, after a question.
- Filing: `⌘Enter` files the plan, `⇧⌘Enter` copies instead of moving or the other way
  round. `Enter` only acts on the row under the cursor.
- Sources and targets, activity: undoing a whole run asks first.
- Git tab: `Esc` in the files goes back to the commits before it closes the tab.
- Repos tab: the status bar names the keys that work right now, marked
  repositories have the color of marked files, and an empty list says why it is
  empty. `Esc` closes the tab, `←` and `→` fold a group, and `Home` and `End`
  work in the menu of a row.
- Cleaning up branches and worktrees asks before it deletes, in the Git tab and
  in the Repos tab. It names what undo does not bring back.
- Git tab: a question about something undo cannot bring back starts on "Cancel".

### Removed

- Settings: the switch that let Hermes read and write notes. It did nothing since the chat
  is gone.

### Fixed

- Mail read big: the green row is the earlier mail that `Enter` opens. It used to stand on
  the attachment, where no key did anything.
- Mail read big: deleting, moving and filing act on the mail you read, also while other
  mails are marked in the list.
- The Enter key and the space bar are written the same way in every key hint, and the window with the
  suggestions for mails names the space bar in the language of the app.
- Buttons, ticks and choices on the row under the cursor can be read in every theme.
- Mail: without targets, the folder you pick now takes all marked mails, not only the
  one under the cursor.
- Mail: "Send by mail" no longer adds files to a mail that is being sent or was sent.
- Mail: the question before deleting says how many of the marked mails the filter hides.
- Filing: when several rules wait for "run by itself", your yes goes to the rule that was
  asked about.
- Filing: a double click on a file in the plan works.
- Filing: a new target opens with the caret in its name.
- Filing: a rule without a pattern says so under the field.
- Settings: when notes are copied and when they lock again can be read in full.
- Settings: the keyboard reaches the tiles that add the first mailbox.
- A mailbox that cannot be read says so in the list, with "Try again".
- Notes: `⌘V` no longer pastes files into the pane behind the notes.
- "Go to path", the other name and pattern prompts and the connect dialog close
  with one `Esc`, also while you are typing in them.
- A shortcut with `⌘` (`Ctrl` on Windows and Linux) no longer types its letter
  into a text field.
- While a dialog of a report is open, shortcuts no longer act behind it.
- `Esc` closes the dialog for a new report while nothing is filled in.
- Space tab: undo brings back everything a delete moved to the trash, also from
  several folders.
- Space tab: files moved to the trash are no longer reported as deleted and freed
  when the trash was not emptied.
- Space tab: "All safe ones deleted" shows only when every safe folder is gone.
- Space tab: without a license nothing is deleted for good either.
- Space tab: `⌘Z` in the list brings the files back from the trash.
- Space tab: a removed worktree whose branch Git kept says so.
- Space tab: when the trash refuses or the license is missing, the status bar of the
  tab says why. An undo that failed can be tried again.
- Space tab: what undo brings back is in the list again after the next measuring, also
  while a result is open.
- Git tab: when discarding fails halfway, the changes already discarded come back.
  If one cannot be restored, the notice names it and "Undo" tries again.
- Git tab: when "stash and switch" cannot switch, your changes come back, or the
  notice says that they are in the stash.
- Git tab: discarding a deleted file no longer deletes a new folder of the same
  name with everything in it. ncrs refuses when it cannot keep a copy.
- Git tab: "Discard all" works when a folder took the place of a file, or a link
  the place of a folder, and "Undo" brings both back.
- Git tab: "Discard all" leaves changes inside a submodule alone.
- Git tab: undoing the deletion of a branch brings back its upstream too.
- Reports: handing a search over to a reports page that was already open showed
  nothing, so Save or Export could hit the report chosen before.
- `/` and `*` work on keyboards that type them with Shift, such as the German
  one.
- macOS: `F3`, `F5`, `⌘V` and other keys of the menu bar no longer act on the file
  panes while another tab or the trash is in front.
- `Esc` in the command palette and the command line, and in the filter of the
  system monitor, does one thing and not two.
- A tap on `⌥` opens no menu behind a dialog or the trash, nor while you write a
  commit message.
- While the trash hides the file pane, no command reaches the hidden file, neither from
  the function bar nor from the command list.
- The path field, a rename and the command line close when another page comes to the
  front, so the first `Esc` and the arrow keys work there at once.
- Git clean-up: the number of server branches includes those of worktrees.
- Repos clean-up: undo brings deleted branches back after you closed the result,
  as the page says. Closing it used to lose them.
- Clean-up of branches: a branch that could not be deleted on the server is
  reported as still being there, with the reason. It used to say "deleted".
- Git clean-up: the dialog stays open while it deletes, so the result is not lost.
  A server that does not answer ends the wait after five minutes.
- Git tab: while a question is open, the status bar names the keys of the question.
- Repos tab: "Retry failed" rests while the clean-up is open, so nothing pulls into
  a repository that is just being cleaned up.
- Repos tab: the folder of a deleted worktree leaves the list and does not come
  back as "not reachable".
- Repos tab: a fetch says how far a branch is behind and no longer claims the
  commits were taken over, and an action started right after the tab opened waits
  for the repositories to be read and does not report them as failed.
- Repos tab: back from a Git tab the list shows what you did there, and an open
  Git tab shows what an action in the Repos tab did.
- Repos tab: the numbers in the head, the box over the list and "Only problems"
  with "Retry failed" count and show the right repositories.
- Lists scroll with the cursor at once. After `End`, `Page Down` and similar keys
  the list used to follow only with the next key.

## [2.0.7] — 2026-12-22

### Fixed

- Windows: ncrs did not start on a Windows without the Microsoft Visual C++
  runtime. The archives now carry it, and the install script puts it next to
  `ncrs.exe`.
- Hermes: after you answered a single question about a watched folder, files
  that had come before the answer and were not read yet stayed where they were.
  They are filed by themselves again.
- Deleting and "Extract here" while another job runs no longer freeze the window
  on a network drive that does not answer.
- An archive ncrs itself changes is still unpacked when one panel shows it
  through a linked folder.
- Hermes: a rule kept saying "0 filed" after a run had filed files by it. It now
  counts them, and an undo takes them off again. Runs from before this version
  are not counted, because they did not record their rule.
- `Esc` in a text field of a Hermes dialog only left the field, and a second one
  was needed to close the dialog. One is enough now. A rule with changes you
  typed still stays open until you save or cancel it.

## [2.0.6] — 2026-12-16

### Fixed

- Hermes: a folder switched to "Watch" left everything alone that was in it at
  that moment, also what had come since you last filed it. Now Hermes catches up
  on those files by itself; only older ones wait for the plan. Folders that are
  watched already catch up at the next start. On a drive of its own, such as a
  USB stick, everything already there still waits for the plan.

## [2.0.5] — 2026-12-16

### Fixed

- Lines between two areas could be dragged in a few places only, stopped at
  limits that made no sense and looked different everywhere. Every line between
  two areas, in all tabs, can now be dragged: it looks the same, shows its size
  while you drag, goes back with a double click, and ncrs remembers it. `Esc`
  while dragging puts it back. The margins around lists, previews and side panes
  are the same everywhere too.
- Git tab: with many local changes the list did not follow the chosen file, so
  the lower ones could not be reached with the arrow keys.
- Hermes: switching a source to "Watch" left the files already in the folder
  where they were without saying so. The dialog now says it and offers "Save and
  show plan" for them. The activity page names the folders and mailboxes being
  watched, and its second view is called "Mail rules", which is what it counts.
- Hermes: a source switched to "Watch" while its plan was open did not remember
  what was in the folder. Files that arrived before the next start of ncrs then
  counted as old and were never filed.
- Hermes: the history on the Filing page and the activity page showed a new run
  only after the page was opened again.
- Monitor: in a narrow task table the names of the programs were the first thing
  to go, and long running times were cut. The names now stay, and the drives lead
  the side pane, so "Free up space" is in view without scrolling.
- Long names in the folder comparison and of worktrees in a narrow side pane end
  in `…` instead of being cut off or missing.
- A copy in the background blocked everything else. Copying, packing, extracting
  and deleting now wait in a queue that you can reorder, and start in order.
- Copying to a full disk failed only after minutes. ncrs checks the free space
  before it starts, and refuses files of 4 GiB and more for a FAT32 drive.
- The progress of a copy to a USB stick ran ahead of the stick. It now shows what
  has arrived there; single large files and archives show progress as well.
- Linux: the drive menu lists mounts and plugged-in drives it missed before, the
  installer works without curl, and keys that GNOME keeps for itself have
  replacements: `Ctrl+F1`, `Ctrl+F2`, `Ctrl+Shift+F5` and `Ctrl+Shift+F`.
- A new file in the folder no longer closes an open context menu.
- The context menu opens under its row again: in the Git tab for a changed file,
  in the Mail tab, and in "Free up space" during and after a cleanup.
- "Later" on the question about documents without text put it off for good. ncrs
  asks again at the next start, and the Index settings have a button for it.
- Mail: replies stay in their thread, an unsent new mail is not dropped by `Esc`
  without a question, and actions on a mail keep to the folder it lies in.
- Git: discarding and stashing keep symbolic links and staged changes as they
  were, and applying a stash is refused during an open merge.

## [2.0.4] — 2026-12-09

### Fixed

- A long line in a diff in the Git tab ended in `…` and could not be scrolled,
  so a change at its end was not visible. Diff lines now wrap; side by side,
  both halves of a row grow to the same height. Jumping to the next or previous
  change lands on it also when lines above it wrap.
- Free up space: every log row keeps its own time, skipped folders of one kind
  and reason share one counted row, worktrees show their folder name with the
  branch, and a group no longer counts worktrees that were removed.

## [2.0.3] — 2026-12-09

### Fixed

- A click on a worktree in the Git tab opened it in a tab of its own at once.
  A click now selects the row, a double click or `Enter` opens it, and
  `Cmd+Backspace` (`Ctrl+Backspace` on Linux and Windows) asks to remove the
  worktree you clicked.
- Pulling or switching many repositories in the Repos tab skipped every
  repository with an untracked file, such as a `.DS_Store`. Only changed tracked
  files stop it now; when an untracked file is in the way, git stops by itself
  and the row shows why.
- A text field opened with a shortcut, such as Go to folder with `Cmd+G`, typed
  the letter when you pressed `Cmd+V`, `Cmd+C` or `Cmd+A` without releasing
  `Cmd` first. Same with `Ctrl` on Linux and Windows.

## [2.0.2] — 2026-12-07

### Changed

- No changes to the app. This release brings the fixes of 2.0.1 to the Mac App
  Store, where 2.0.1 was not uploaded.

## [2.0.1] — 2026-12-07

### Fixed

- The context menu of the file panels closed by itself after a few seconds
  while something changed in the folder shown. It now stays open as long as the
  file under the cursor is still there.
- `Enter` and `→` on "More" or "Hermes" in the context menu opened the submenu
  and closed it again at once when the mouse pointer rested over the menu.

## [2.0.0] — 2026-12-06

### Added

- Mail as a source. Add Outlook (you sign in in the browser), Gmail with an app
  password or any IMAP account under Settings › Accounts. Passwords and tokens
  stay in the system keychain. Mails and their attachments go into the index and
  the search, and a file shows the mail it came from.
- A Mail tab with the list of all inboxes or one mailbox, the mail beside it or
  read big, reply, files sent by mail, and a menu on each row. Deleting a mail
  takes `F8` and a confirmation, and ncrs never deletes
  one by itself.
- Filing works on mail: a mailbox as a source, conditions on subject, sender,
  attachment name, account and folder, and a mail part in a rule (move the mail
  afterwards). A plan runs on OK or, once you allow it, by itself; every run
  shows on the activity page and can be put back there.
- Hermes suggests rules from the mail you filed before.
- Free up space (the Space tab): shows why the disk is full and
  clears the part that is safe. The confirmation lists merged worktrees apart
  from the folders that are made again (merged worktrees are not offered in the
  App Store build, where git may not write).
- Git tab: a stash shows its files and its diff, you can select a range of
  commits and look at them together, branches can be marked and deleted several
  at once, and images show before and after.
- Filing can keep the original file name ("Original name"), and the date is read
  from the text of the document, so files that stayed behind for want of a date
  are filed.
- The Filing plan shows its rows and the progress while it is still reading.
- PRIVACY.md describes the mail accounts: what is stored, what is fetched and
  where mail text lives.
- A first-start dialog "Set up ncrs": the index encrypted, unencrypted or not at
  all, with a list of what works without it. "Set up index" in the Mail tab, the
  search and the settings opens the same dialog.

### Changed

- Settings › Servers is now Settings › Accounts and holds the mail accounts as
  well as the SFTP servers.
- The Hermes chat is gone, and `F2` is free again. Filing is set up and run on
  the Hermes pages of the settings tab; saved chats are deleted at the start, and
  the setting "Delete chats after" with them.
- Hermes is no longer marked as a beta.
- ncrs no longer creates an encrypted index on its own at the first start; it
  asks first.
- Mail syncs in the background as soon as an account is saved, one connection
  per account, also with the Mail tab closed. After the browser sign-in the
  account dialog says which address you signed in as.

### Fixed

- Filing on the Mac: Vision reads one page at a time, so a large folder no
  longer freezes while the scans are read.
- Git: push and hooks find `yarn` and `node` also when ncrs was started from
  the Finder, because git now gets the PATH of your login shell.
- Git: "Discard all" takes back a stash that was applied, whole.
- Mail: when the sign-in or the index fails before the connection, the account
  says so, instead of an empty mail list.
- The account table in Settings › Accounts no longer cuts off columns.

## [1.8.0] — 2026-11-26

### Added

- Sorting works with sources, targets and rules: several sources and several
  targets, freely combined, with file name patterns to include or exclude.
- A source is filed once or watched, moves or copies, and has its own answer
  for files without text and for files that match several targets (ask, skip or
  copy to all).
- Hermes suggests a scheme or further rules for a target, or a rule for one
  file. Nothing is saved before you take it.
- Context menu of a folder: "File…", "Watch as source…" and "Set up as target…".
- Git tab: a header with repository, branch, state and worktree, panes you can
  resize, sidebar sections, and your local changes as a row of the graph with
  staging and commit next to it. "Ignore…" adds a file, its folder or its type
  to `.gitignore`.
- Git: context menu of a commit (check out, branch, tag, cherry-pick, revert,
  reset, compare), file history that follows renames, and blame.
- Git: pull fast-forward only, force push with lease, a dialog for passwords git
  asks for (nothing is stored), and fetching in the background.
- Git: clean up merged branches and worktrees, each with its reason, in one
  repository or in several.
- Repos tab: all repositories in one list with favorites and state; switch to
  the default branch, pull and fetch for the marked ones.
- All Git and Repos actions have a key, are in the command list (F1) and can be
  changed in `[keys.git]` and `[keys.repos]`. In the App Store build Git stays
  read only.

### Changed

- One page, Settings › Sorting, holds sources, targets with their rules and the
  history with undo. It replaces the separate pages for rules and questions.
- Rules decide where a file goes. The AI no longer picks a folder; a file no
  rule matches stays where it is, and a pattern with a missing value files
  nothing.
- The plan shows the source on the left and the targets on the right. Nothing
  moves before "Copy" or "Move".
- Watching a source leaves the files that are in it already; they appear only in
  the plan.
- The chat recognises the order of a folder and opens the suggestions. It files
  nothing itself and can still put back the last run.
- Folders set up in an older version are read as sources and targets. The first
  change writes them in the new form and keeps the old settings file as
  `config.toml.before-1.8.0`. ncrs 1.7 and older cannot read the new settings.

### Removed

- The read folder and write folder roles, continuous filing as a command of its
  own, and the chat's filing runs.

### Fixed

- ncrs quits cleanly while an AI model is loaded.
- A run that was put back only in part can be put back again.
- The idle load of 1.7.1, where Hermes kept preparing folder suggestions.
- A long worktree path no longer pushes the Git toolbar and filter out of the
  window, and greyed icon buttons look greyed.

## [1.7.1] — 2026-11-25

### Changed

- Filing places files the way the archive already does: senders are matched
  across spellings, account numbers count, alike files are asked about once,
  and a folder without a name pattern keeps the incoming name.
- The filing tab marks places that are only the AI's guess as unsure, and
  "Move only N sure" moves the sure files and leaves the rest in the read
  folder. Continuous filing files only sure places.
- The filing tab shows what is decided without the AI right after reading
  (already there, placed by rules or neighbours, unreadable), instead of
  showing every file as waiting until the AI's first answer.
- The AI chooses folders much faster in a large write folder: the folder list
  is read once per plan instead of once per round (with 370 folders, a round
  went from about 50 s to a few seconds).

### Fixed

- Filing into a Cryptomator vault: drives that refuse the quarantine mark no
  longer stop a move or copy.
- Continuous filing of new downloads did not start.
- The file panels show the folders without the moved files after a filing run.
- A file the background filing left in place is offered to it once per start,
  not again on every rescan.

## [1.7.0] — 2026-11-23

### Added

- Git actions in the Git tab, using the git installed on your computer: stage
  and unstage hunks or files, discard with a confirmation, commit, amend and
  undo; create, rename, check out and delete branches (with a warning for
  unmerged ones), also remote branches; fetch, pull (merge or rebase, asked
  once) and push, and a "pull first" offer when a push is rejected; resolve
  merge and rebase conflicts block by block (mine, theirs, both), mark
  resolved, continue or abort; stash, apply, pop and drop. A Git group in the
  command list while a Git tab is shown. Read-only git calls run without the
  repository's hooks and filters. Write actions are off in the App Store build.
- Hermes questions page: open questions grouped by kind, each answered per row
  or per group (target taken, date, amount, rule, sender, no rule). New: "already
  filed" for inbox scans whose content is already in the archive, to move the
  copy to the trash or ignore it.
- Hermes activity page: what Hermes is doing now and the last runs, newest first.
- "Clarify in chat" and the quick fix menu open the chat about the document.
- Continuous filing: new files in a read folder are filed by Hermes on their
  own when it is sure; the rest goes to the questions page. Also available as
  commands to file once, file continuously and stop.
- App Store: try ncrs free for 14 days, then buy the full version once. Without
  it, viewing, browsing and searching stay free; changes are locked. Whoever
  bought ncrs before 1.7.0 keeps everything. Settings › General › Full version
  shows the state, and the status bar reminds you in the last three days of the
  trial. Homebrew, Linux and Windows stay free and unchanged.
- Screenshots and store pictures show the current features: Git tab, Filing
  tab, notes, document search, compare, batch rename, monitor and viewer.

### Changed

- The App Store build needs macOS 13 or later.
- Many tabs fit in the title bar: they shrink to fit, then page with ‹ ›, and
  the active tab stays in view. The left and right path tabs stay pinned. The
  Hermes chip and the commands button are gone from the title bar; the command
  list stays on `Shift`+`Cmd`+`P` and `F1`.
- In narrow windows the Git tab gives the detail pane the sidebar width and
  hides the SHA column, so commit messages keep their room.
- The app and package descriptions name Git, SFTP, archives and AI document
  filing.
- A target Hermes took is compared against the pattern of the planning rule.
- Filing actions are refused in archives and on servers.

### Fixed

- The review count in the sidebar, the badge and the questions page is the same
  number.
- A document you filed or moved into a write folder yourself no longer keeps an
  open review.
- Git: undo backups and restores refuse symbolic links, values you type never
  reach git as options, and credentials in remote URLs are removed from error
  details.
- The monitor keeps the cursor on the first row until you move it.

## [1.6.0] — 2026-11-21

### Added

- Git status in the panels: a status column per file (M, A, ?, D) inside a
  repository, a ⎇ mark on folders that are repositories, and the branch,
  ahead/behind and changed count in the status line.
- A Git tab (`Shift`+`Cmd`+`G`, `Shift`+`Ctrl`+`G` on Linux and Windows), one
  per repository and as many as you like: history graph, branches, tags and
  worktrees, commit details with +/− per file, side-by-side and unified diff,
  and a filter by message, author or SHA. The arrow keys repeat while held;
  `←`/`→` move between the areas.
- Encrypted notes: AES-256-GCM, the key in the system credential store and a
  recovery key for another computer. `Cmd`+`L` (`Ctrl`+`L`) or a click on the lock locks
  and unlocks; Touch ID on macOS and Windows Hello on Windows confirm before
  the key is read. A sync folder for notes under Settings › Notes.
- Notes by keyboard: `Cmd`+`F` searches, `F7` makes a folder, `F4` edits,
  `←`/`→` fold folders.
- Hermes keeps its chats: listed by Today, Yesterday and Earlier, to open,
  continue or delete; Settings › Hermes can remove them after 30 or 90 days.
- Open in ncrs from other apps: folders and files handed over by the system
  open in the active panel, with the cursor on the file.
- Go to path (`Cmd`+`G`, `Ctrl`+`G` on Linux and Windows): paste a path, the
  active panel opens the folder or puts the cursor on the file.
- Tag and untag by pattern with `+` and `-`.
- The favourites bar takes more than five favourites, the rest behind ».
- Folder sizes are measured in the background, with the running total in the
  row and a progress bar in the status line.
- The status bar shows what Hermes is preparing, with the files still left.

### Security

- SFTP: revoked keys and host patterns in `known_hosts` are honoured in all
  their forms. Please update.
- SFTP: ncrs's own `known_hosts` records only plain host names.
- Debug output of the AI connection holds nothing derived from your API key.

### Fixed

- Copy, move, rename, delete and unpacking never overwrite or lose data: files
  are written under a hidden name first and put in place at the end, and a move
  removes the original only after the copy has been compared with it. What
  changed in the original meanwhile stays where it was.
- Files and folders copied out of an archive carry the download mark of the
  archive, including folders such as `.app` bundles.
- Files with very long names can be copied and moved again.
- Files and folders downloaded over SFTP never get write access for other users.
- A note that is a link leading out of the notes folder is no longer written
  through; saving reports an error instead.
- Notes are kept safe on save, reload and when files change outside the app.
- "Stop and quit" no longer stops a running job when an unsaved note holds the
  quit back, and a confirmed quit no longer skips the question for later jobs.
- Leftovers of interrupted copies are removed without touching a copy that is
  still being written, and a folder is looked through at most once an hour.
- Copying onto FAT or exFAT drives no longer fails for files that carry a
  download mark on Windows.
- The Filing tab says "needs the built-in language model" for the files an own
  AI server cannot place, instead of showing "reading …" for ever; Hermes in the
  chat says so once and goes on with the files the rules can place.
- A file tagged "no folder" keeps the tag while another write folder still has a
  current "no folder" answer for it.
- Closing ncrs while a long text recognition runs no longer counts as a crash
  of that file; two such closes do not put a healthy file aside.
- Hermes no longer shows a technical English reason when its model cannot
  start; the sentence is in your language and appears once.
- `install.ps1 -Uninstall` removes only the files its install wrote, like
  `install.sh --uninstall`, and both installers leave other files in an
  existing `backends` folder alone.
- A document in the inbox that Hermes asked you about is not sent to the AI a
  second time at the next scan.

- A `body.txt` beside its `.eml` is the mail's text, not a document: the Filing
  tab and the watched-folder intake leave it alone.
- The window no longer waits for the index while a filing run or the intake
  holds it.
- The chat's answer to "Always" says that rules file at once and everything
  else waits for your OK.
- The Filing tab no longer tags files "no folder" when the model on your own
  server cannot choose folders; it says so and leaves the files alone, and the
  Copy and Move buttons work again.
- Hermes says in your language why its model failed: not reachable, answered
  nothing usable, no consent, or could not be loaded.
- The Updates page shows the day of the last check when an older settings file
  has no result of it, instead of "No check for updates has finished yet."
- A refused API key is tried again once you correct it, without waiting out the
  pause.
- A file that was being read when you closed ncrs is read again at the next
  start; only a file that crashed the reader at two starts in a row is skipped,
  and "Process again" reads it anyway.
- `ncrs --version` prints the same version the About card shows.
- The install scripts are attached to each release and listed in
  `SHA256SUMS`; `install.sh --uninstall` removes only the files its install
  wrote.
- Locked notes no longer leave a readable copy in sync targets.
- Two-way note sync no longer brings back a note deleted here, and leaves the
  sync folder alone when the notes folder cannot be read.
- Unpacking several archives carries on after one fails and says how many were
  unpacked.
- A rename that finishes late updates search hits, folder sizes and the other
  panel.
- Scripts and disk images (`.iso`, `.img`, `.vhd`, `.vhdx`, `.dmg`) opened
  through a file type rule are treated like other runnable files.
- Files downloaded from SFTP servers are marked as downloaded, like browser
  downloads.
- On Windows, moving folders that contain links which could not be copied no
  longer fails at the end, and opening a drive root from Explorer works.
- Hermes: stopping a chat stops reading the folder; an older plan no longer ends
  a newer one; files given the same name in one folder are numbered, also when
  the names differ only in case.
- Hermes stays paused while it is switched off, and switching it on resumes only
  the pause it set itself.
- The local model answers promptly while the pointer moves.
- A server that refuses a single document is paused for a minute, not an hour.
- A file excluded while it is being read is no longer filed; Windows paths
  ending in a dot or space, or naming a device, are kept exact.
- Rules and review entries never reuse the number of a deleted one.
- Tag exceptions are kept per tag group, so a sender and an own tag with the
  same name no longer affect each other.
- A value left by a deleted rule is no longer replaced when documents are read
  again.
- A file Hermes set aside as "not a document" is read again when a different
  file takes its place.
- Files deleted or moved out of a watched folder are updated in the index right
  away; a mail body taken in before its mail is dropped when the mail arrives.
- Inbox files that are already filed are not read again on every start.
- Scanned PDFs with many large pages keep memory use bounded.
- After an OCR model is downloaded, documents without text are read again.
- The recovery key of a new encrypted index is shown again if ncrs closed before
  it was confirmed.
- Chat rules keep seeing your document kinds and existing rules while a filing
  run is busy.
- Folder rows in the Git view no longer show a fold marker.
- On macOS, Pictures, Music and Movies get the privacy hint when access is
  blocked.

### Changed

- The window stays responsive while the built-in model works: the model waits
  while you type or move the mouse.
- Notes, the Git tab and the Filing tab draw their trees with one compact row.
- `F10` closes the window at once and frees the model before ncrs exits.
- An AI server on another computer is now agreed to for three kinds of data
  one by one: incoming documents, filed documents, and folders with file names.
  Of a kind you have not agreed to, nothing is sent. A settings file with the
  single agreement of before no longer counts: the AI page says so, and you
  allow each kind again.
- Sender aliases can no longer be confirmed: the offers are gone. Earlier notes
  and the README described confirmed aliases as a feature; the sender is read
  from the letterhead or the footer, and an alias that was stored earlier is
  still used for its identifier.
- `PRIVACY.md`, `SECURITY.md`, the README and the consent card for an AI server
  on another computer now list what is sent and where to, and what ncrs keeps
  on your computer.

## [1.5.1] — 2026-11-15

### Added

- A "Filing" tab: the read folder on the left, the write folder as a tree on
  the right, planned live while the model reads. The tab title shows how far
  it is. New names are shown with the old scan name beside them.
- In the Filing tab, `F2` renames a file, `F6` picks another folder inside the
  write folder and `F8` leaves it where it is. "Copy N" or "Move N" files them
  in one run, "Delete duplicates in the read folder" trashes files that are
  already in the write folder, and the chat reports the run with its undo.

### Changed

- Filing a read folder from the Hermes chat hands over to the Filing tab
  instead of showing trial cards in the chat.
- Files Hermes files without a naming pattern get a name from their date,
  sender and kind, numbered when two would collide.
- Files that stay get a tag, "Hermes: unreadable" or "Hermes: no folder".

## [1.5.0] — 2026-11-13

### Added

- F3 on a Markdown file opens it in a viewer tab, rendered or as source, with
  "Open externally" and "Edit F4". Links to other Markdown files open in the
  tab, web links in the browser and links to other files in the active panel.
- Settings › Programs has "F3 by file type": for each set of endings, F3 opens
  the file in the viewer, with the system or with a program of your choice.
  Markdown opens in the viewer unless you change it.
- Notes: a tab with Markdown notes kept as `.md` files in a folder (`~/Notes`
  by default, created with the first note), a folder tree, full-text search,
  and editing with a live view beside it on wide windows.
- "Note on file" (⇧⌘N) in the context menu writes a note about a file. The file
  row shows a mark and the status bar the note's first line. The note follows
  the file when Hermes sees it moved.
- "Process again" on marked files and folders. When more than one file in a
  read folder would be processed again, ncrs asks first.
- "Extract here" in the context menu of an archive: one top entry lands next to
  the archive, several land in a folder named after it.
- "Pack…" in the context menu. The pack dialog has a format choice (zip, 7z,
  tar, tar.gz, tar.zst) that changes the ending of the name.

## [1.4.2] — 2026-11-13

### Changed

- The built-in AI model is now Qwen3.5 4B (about 2.7 GB, one download) instead
  of Qwen3 4B. Once the new model is checked and loaded, the file of the old
  one is deleted from the `ai-models` folder.

### Fixed

- The Index page counts only the documents in "Read only" folders. "The rest
  runs in the background" shows only while documents are still waiting for the
  AI.
- Documents waiting in a read folder for an answer that were never read are now
  read in the background. Their question stays open and nothing is moved.
- Pictures without any text and files that are no documents (code, chat
  exports, screenshots) no longer become questions: Hermes excludes them, as if
  you had excluded them yourself.
- A folder whose files were all excluded no longer shows them as questions.

### Security

- The index uses SQLCipher 4.20 on SQLite 3.54.1, which fixes RUSTSEC-2026-0502
  (uninitialized memory read for a database opened with a foreign `-wal` file).

## [1.4.1] — 2026-11-11

### Changed

- One AI page in Settings. At the top, one switch turns Hermes On or Off: off,
  no read folder is watched and no model is asked. Below it, "Where does the
  model run?" chooses "This computer" or "Own server"; address, model and key
  of the own server are fields on the page instead of a dialog. A server you
  saved is used right away, without another switch. Index now shows only what
  the index reads, Sorting only the read folders, the order and the history.
- While Hermes is off, a dim "Hermes off" chip in the title bar opens the AI
  page. Switching Hermes off while it reads pauses the reader at once.
- Before anything goes to a server on another computer, the AI page lists what
  would be sent and asks once for each server ("Allow"). Without that
  approval nothing is sent, also for a server saved before this version.
- Enter on an app bundle on macOS asks first, like for any file that could run.

### Fixed

- Values typed in Settings are saved when ncrs quits, and a second quit works
  although a typed value is still wrong.
- Escape no longer closes a rule or report dialog that has typed input.
- Compare folders no longer loops on symbolic links.
- Stopping a batch rename with the abort key leaves the remaining entries
  alone and puts the names back.
- The abort key also stops a folder size count that is running.
- The favourites key and the menu entry act on the same folder.
- Copies made from inside an archive keep the mark of a downloaded file on
  Windows and still refuse to run as programs.
- A trash journal that cannot be read is set aside and deletions are recorded
  again.
- The privacy block message appears only for places macOS protects.
- A double click is ignored when the row moved since the first click.

## [1.4.0] — 2026-11-10

### Added

- A favourites bar between the path tabs and the column headers: one slot per
  favourite (the first five), opened by click or Cmd/Ctrl+1 to 5. Right-click a
  slot to open it in the other panel, move it or remove it. The new Favourites
  settings page switches the bar and orders the folders.
- Compare folders (in the command list): a Compare column marks entries that
  are the same, newer on one side or only on one side, a bar counts them and
  "Only differences" hides the rest. Sync copies in either or both directions;
  what it would delete is listed for confirmation and goes to the trash.
  Deleting is off on servers and in archives.
- Batch rename: Shift+F6 with two or more tagged entries renames them by a
  pattern of name, part of the name, counter, date modified, date taken,
  extension and, for read documents, sender, document date, kind and amount.
  Find and replace takes regular expressions, the preview marks clashes, and
  "Undo rename" in the command list puts the old names back.
- Own AI server: Hermes can use any OpenAI-compatible server instead of the
  local model, including OpenAI, OpenRouter and Anthropic. The key is kept in
  the keychain, "Test connection" lists the server's models, and a server off
  this machine needs the "I understand" tick first. Plain http only on this
  machine; redirects are not followed. When the server fails, the "AI model"
  row on the Index page and the Hermes chip in the title bar say why.
- The Usage settings page counts requests and tokens sent to the own server,
  with tokens per day and the cost where the server reports a price.
- Server login with ssh keys: the ssh-agent, key files with a passphrase
  dialog, and host aliases from `~/.ssh/config`. A remembered password goes
  first. RSA key files are not read; RSA keys work through the ssh-agent.
- The index records where every document came from.

### Changed

- The 1.4.0 style guide: yellow only marks keyboard focus (a 1 px border),
  switched-on states use the primary fill, the rest stays grey, and danger
  buttons are red. One corner radius and one spacing scale everywhere,
  headings are bold, and tagged rows, chips and tag buttons share the tagged
  colour. The recovery key shows on one line with the requested block framed.
- Tab stays inside the shown tab; Ctrl+Tab and Ctrl+Shift+Tab walk the open
  tabs and keep the active panel.
- Enter and a double click open a file like the Finder does, with the system's
  own program. A file that could run (a script, an executable, an installer)
  asks first, with Cancel selected. On macOS an app bundle starts directly, and
  "Show package contents" in its context menu enters it as a folder.
- On macOS the sort keys are now Option+Cmd+1 (name), Option+Cmd+2 (size) and
  Option+Cmd+3 (modified), because Cmd+1 to 5 open the favourites.

### Fixed

- Panels count their rows again when the font size changes, so the file list
  reaches the bottom after a smaller size.
- Copied files keep their modification time.

## [1.3.0] — 2026-11-08

### Added

- Panel columns: name, icon, size, modified, created, type, extension,
  permissions, owner, group, access and link target. Choose them from the
  context menu of a panel header or on the new Columns settings page, for both
  panels or per panel. Drag a title edge to change a width; widths are saved.
  The date and size formats are settings.
- An icon column in front of the name, with distinct icons for folder kinds,
  links, broken links and file types.
- The Appearance settings page chooses the font (the system monospace font, the
  bundled font or any installed monospace family) and its size, with a live
  preview. Everything in the window scales with the size.
- "Permissions…" in the context menu, the File menu, the command list and on
  `Alt`+`Cmd`+`R` shows and changes the access rights of one or many entries,
  as checkboxes or an octal value. For folders it can also change their
  contents (files as above or without execute, folders as above or
  unchanged). It runs in the background with progress and cancel, and never
  follows links. On Windows only read-only can be changed.
- Update check: an Updates settings page with the installed version, a switch
  for the check, and how to install a newer release (release notes or the
  package manager command). ncrs asks GitHub at most once a day; the check is
  on by default only for direct downloads, and the App Store build has none.
  A dot on the status bar version marks a newer release; pressing the version
  opens the Updates page.
- A rule can be limited to one read folder: with more than one read folder,
  the Hermes chat proposal offers "Only from …".
- The search has a folder row that shows where it looks. Type a path there
  (`~` for home) or pick one with "Choose…"; a folder that does not exist or
  may not be read says so. A search without hits names its folder.
- Settings, the system monitor and the Hermes chat stay open as tabs in the
  title bar. F12, `Cmd`+`,` and F2 switch to an open tab.
- With the panels shown, `Tab` and `Shift`+`Tab` switch between the left and
  right panel, and `Left` and `Right` pick a panel. `Ctrl`+`Tab` and
  `Ctrl`+`Shift`+`Tab` walk all open tabs. All of them are key actions in the
  new Go menu; your own bindings of these keys win.
- Every settings page works with the arrow keys: rows, dropdowns, each button
  of a row. A dropdown opened by keyboard floats below its field.

### Changed

- Pressing the version in the status bar opens the Updates page instead of
  the About card.
- A link to a folder shows as `~name` like any other link, not as `/name`.
- Picking a setting in the command list (F1) brings a hidden settings tab
  forward.

### Fixed

- Pasting a path into the command line no longer creates a file.
- Bitmap-only fonts (such as "GB18030 Bitmap" on macOS) are left out of the
  font list; drawing them crashed the app.
- `install.ps1` on Windows on ARM installs the x64 build instead of asking for
  an archive that does not exist.
- The README lists `brew trust` for the tap, which newer Homebrew needs.

## [1.2.0] — 2026-11-06

### Added

- The right-click menu of a file list has "Add to favourites" (the folder under
  the cursor, else the panel's folder) and, for a favourite, "Remove from
  favourites". Left out in archives, on servers and in hit lists.
- The status bar shows the version of the app at its right end; pressing it
  opens the About card.
- The Windows build has an icon and the version info in its file properties.
- On Windows and x86_64 Linux the built-in AI model uses a Vulkan GPU if a
  driver is present and the CPU otherwise; Settings › Index shows which.
  `ncrs --check-ai <folder>` loads the model from a folder and reports the
  device and the time of three sentences.
- The Rules page has a form to make and change rules; while it holds unsaved
  changes, the rule list waits until you save or cancel. Conditions combine as
  "all of", "any of" and "not", and test a tag, a word, the sender, the sender
  address, the recipient, an IBAN (checked by its check digits while you
  type), a tax number or the folder. The form
  opens prefilled from a review item, a quick fix (`Cmd`+`.` / `Ctrl`+`.`) or a
  rule suggestion, and shows which documents the rule would match while you
  edit it.
- Tags: every document ncrs has read carries tags derived from its fields
  (kind, sender, recipient, year) and tags of your own, which stay when a
  document is read again. Rules can test tags ("invoice and firma-a"), and a
  tag also finds the more specific tags below it ("firma-a" finds
  "firma-a-gmbh"). The
  Tags page lists all tags, chooses with a tick which ones the file list
  shows, and renames or deletes your own.
- File lists show the tags of a document after its name (up to three, then
  "+1"). The command list switches them on and off.
- The search has filters for the documents ncrs has read: Tags, Kind, Year,
  Sender and Recipient. With a filter set, it lists the matching documents
  below the search folder with their tags, date, amount and the piece of text
  around the words, and adds the sum when all amounts share one currency.
  "Save as report" turns the search into a report; a report opened in the
  search can be updated there. Quick Open lists matching documents in a
  Documents section.
- Reports (before: saved queries) say what they are for, start from templates
  (invoices of a year, contracts, open invoices), can ask for a sender and show
  the sum of the amounts per currency.
- One list of known document kinds (invoice, credit note, contract and so on),
  shown in your language everywhere, so "invoice" and "Rechnung" are the same
  kind. `[[kinds]]` entries in `config.toml` add own kinds or more words.
- Recipient is a field of its own, read from the address block.
- The sender is detected without the AI, from the letterhead, the footer or an
  identifier of a confirmed sender alias (IBAN, tax number, e-mail or web
  domain). Freemail domains and your own identifiers are never offered as an
  alias.
- Folder sizes on request, from the command list and the context menu.
- The App Store build restores files from the trash, as the other builds do.
- Signed package repositories for apt, dnf and zypper; see the README.
- Futurama language variants `en-futurama` and `de-futurama`, switched on with
  "Futurama names" in the language settings.
- Search hits open as a list in the left or right panel ("Hits as list"), where
  they can be copied, moved, packed and deleted together. Files with equal
  names from different folders are numbered (`invoice.pdf`, `invoice (2).pdf`);
  packing can keep the folders below the search directory.
- The Hermes chat (`F2`, Beta): tell Hermes a folder and it reads how it is
  ordered, shows a trial run of what it would file and files only after you
  confirm. It can also trash duplicates, and the last run can be undone. `Esc`
  closes it.
- Hermes understands typed sentences with the built-in AI model, on this
  computer. It confirms every action before it runs. Without the model it
  offers the download in the chat.
- For the files a trial run leaves where they are, Hermes asks where each
  larger group belongs (by sender, then by kind). Each answer becomes a rule
  that later runs keep and that the Rules page can take back.
- Status and errors shows whether the AI model computes on the graphics card
  or the processor.
- The Hermes chat greets at once while the filing module is still starting;
  what you type or press waits and runs as soon as it is ready. While Hermes
  reads a folder, its line counts the files found and read, and a folder it
  has indexed before is read in seconds: files with the same size and date
  are not opened again. Results arrive even if the chat was closed meanwhile.
- Every Hermes answer ends with buttons, also after an error, an undo or a
  cancel. A folder that is not there (ejected drive) says so and offers
  another one. A sentence that describes an order ("insurance by year") makes
  a rule proposal for that area.
- Scanned pages are cut to their content and enlarged before text
  recognition, so a letter scanned small on a large page is read correctly.
- The AI reads the fields of every indexed document once, new arrivals first,
  and the chat says how many documents it has understood so far.
- Hermes makes filing rules in the chat. Open a folder of your archive and
  Hermes shows how it is ordered as levels: fixed words, the year, the date,
  the sender, the kind and the file name. Change a level in a sentence ("year
  and month together in level 2", "date first in the file name"); the card
  shows each changed level beside what it was and which files would be
  renamed.
- Before a rule is saved, a card shows what it applies to and why (for
  example the sender, because all files share it), where it files, the file
  name, which read folders it takes documents from, how many documents it
  hits with examples, and a dry run that counts the files already in place
  and the files that would move. The condition can be changed in a sentence.
- A saved chat rule is named after the folder it was made in and files new
  documents from the read folders. Opening a folder that already has a rule
  changes that rule instead of adding a second one. Settings › Rules shows
  "created in chat". After saving, Hermes asks separately whether to move the
  existing files now (a click files at once, without asking again): they are renamed on disk, the index and the search
  follow, folders the run empties are removed, and undo brings everything
  back.
- "New chat" in the chat header starts the conversation over; rules, index and
  settings stay.
- `ncrs --data-dir <folder>` keeps config, index, state and journal in that
  folder, with the index key as a file there instead of the keychain, for
  test runs. The status bar names the folder.
- "Open terminal here" in the command list, the File menu and the context
  menu starts a terminal in the folder. Settings › Programs chooses it:
  Automatic takes the first terminal found, a command of your own gets the
  folder as `{path}`. Windows Terminal opens in the folder.
- The menus have sections, submenus (Bookmarks, Places, Hermes) and check
  items for settings that switch on and off.
- A local panel reloads when its folder changes on disk and keeps cursor,
  selection, sort and scroll position. Archives, servers and hit lists keep
  the manual reload.
- Rename in place: `Shift`+`F6`, the context menu or the command list turn the
  name under the cursor into an input with the name without its extension
  selected. `Enter` renames, `Esc` cancels. On servers the file is renamed on
  the server, and the index follows the new name.
- The search finds files and folders by name (patterns like `*.pdf`, several
  separated by `;`, or part of the name). "Search in files" adds the text
  search; then a file must match both.
- A line under each panel counts the files and folders it shows, their size,
  and the selection.
- A Monitor page (`F12`) shows CPU, memory, swap and load, network, drives,
  sensors and a sortable task list. A task can be ended after a confirmation,
  its command line copied, its program's folder opened. Settings can put a
  short readout at the right end of the status bar.
- Development builds show the commit after the version in the status bar.
- The Settings sidebar groups its pages under headings. An installed AI model
  that is switched off offers "Turn on AI" in place.

### Removed

- The filing tab with its sidebar and the dialogs for choosing folders, the
  review list, rule suggestions, sort again, the overview and the first-time
  setup card are gone. Folders, order, runs and the index are in Settings ›
  Index and Settings › Hermes; sorting, reviewing waiting documents, and
  changing an area happen in the Hermes chat. Rules, Tags, Reports and Read
  errors are pages of Settings, listed in its sidebar. The keys `filing_setup`,
  `review_list`, `rule_suggestions`, `reorganisation_plan`, `undo_reorganisation` and
  `hermes_reprocess_folder` no longer exist; an old config that binds one of
  them keeps loading and the binding does nothing.
- The editing form of the review list, the plan preview of sort again, "read
  again with the AI" and filing an unsure document into a chosen folder have
  no replacement yet.
- The Rules, Tags, Reports and Read errors pages work like the rest of
  Settings, so their own keys are gone: the arrow keys and `Space` to move and
  switch, `Delete` to remove, `n` for a new rule or report, `Enter` and `Tab` in
  lists, `Alt`+arrows to reorder rules, `p` to pause, `1`, `2` and `3` for the
  load and `+` and `-` for the workers. Most of these are buttons in a row
  now. Gone without a replacement: moving a cursor through the lists, the
  per-file tick boxes of the read errors (use "Process again" or "Process all
  again"), the table of steps and workers, the fold-away list of a rule's try
  run, and the worker count, which `[filing] load` in `config.toml` still sets.

### Changed

- Rules, Tags, Reports and Read errors are pages of Settings with the same
  rows and buttons as its other pages. "+ Rule" and "+ Report" are buttons in
  the add row; the new-report dialog starts from a template or from nothing.
  The rule dialog is wider, so the value of every condition has room. Rows show
  their whole text, tags under a group are indented, and the read errors have
  "Process all again". Dialogs and buttons say "Remove" where they remove a
  rule, a report or a tag. The footer "Everything lives in config.toml" only shows
  on pages that really come from it, and the line about the loaded AI model is
  in Settings › Index.
- Windows and Linux now show the same kind of font as the Mac: DejaVu Sans Mono
  is embedded in the program file and used everywhere. On Linux this is a
  different font than before; the Mac keeps its system font.
- The words "Ablage", "Eingang" and "Archiv" are gone from the app: Hermes,
  read folder, target folder, order and area take their place. Hermes opens
  the chat with "N documents are waiting for you" when documents wait.
- The Hermes chat talks in plain words. The reading summary says how many
  files it read and how each area is ordered, with a shortened example path.
  Questions name the folder they are about. A trial run that files nothing
  ends with one message and ways on: try again later, show the files one by
  one, pick another folder, or cancel. Answers to a change request say what
  the area looks like today and what it would look like, and the area buttons
  show at most six areas, the largest first.
- The command line moved from `F2` to `Shift`+`F2`; `F2` opens the Hermes chat.
  A `copy = "F2"` of your own keeps working.
- The built-in AI model is now Qwen3 4B (about 2.5 GB, one download) instead
  of Qwen3 0.6B. It also reads the fields of documents.
- The index schema is now 25; the index is migrated on the first start and
  keeps its documents.
- English and German show plain names only ("Filing", "Review", "Status and
  errors", load "Gentle", "Balanced", "Full"). The Futurama names appear only
  in the Futurama variants, beside the plain names. An existing `lang = "en"`
  or `"de"` keeps its language; an unknown `lang` falls back to English with a
  warning.
- The first rule that matches files the document; rules are checked from top
  to bottom.
- The AI only fills fields the rules left open, and a document whose AI answer
  is below the threshold goes to review.
- The separate "Search documents" page is gone; its filters are part of the
  search.
- The protection of the index (encryption) moved to Settings › Filing.
- Settings › Appearance links to the Tags page for the tags in the file list.

### Fixed

- In an archive, the F-key bar dims `F4`, `F6` and `F7`, the right-click menu
  greys out Edit and the command list no longer offers the commands the panel
  refuses.
- The settings page offers "Default" for a viewer or editor you just typed, not
  only after it was saved, so it can be reset to the system default.
- In the Hermes chat, a group of files is named by its sender without a
  leading label ("2 files from Example GmbH"), and the question about files
  Hermes cannot place yet reads "For 3 files I don't know yet where they
  belong. What shall I do?".
- On Windows the app no longer opens a console window; `--version`, `--help`
  and `--check-ai` print to the console they were started from.
- A `[keys]` section that binds `F1` to another action keeps that binding;
  the command palette is then on `Cmd`/`Ctrl`+`Shift`+`P` only.
- A missing AI model no longer opens its download window at the start, which
  left `F2` without effect; the Hermes chat offers the download instead.
- The Hermes chat answers "Start Hermes" however the start ends, and offers a
  way on after a cancelled folder dialog.

## [1.1.1] — 2026-10-30

### Fixed

- The macOS app no longer references a private window blur API, which kept
  the App Store build out of App Review. ncrs never used the blur.

## [1.1.0] — 2026-10-30

### Added

- Files dragged from another app onto a panel are copied into its folder.
- Rows can be dragged from one panel to the other, copying them, or moving
  them with Cmd (macOS) or Shift (elsewhere). The cursor shows which one
  happens. On macOS and Windows rows can also be dragged out of the window,
  into the Finder, Explorer or a browser upload.
- Pasting into a panel takes files, images and text from the clipboard:
  files are copied in, an image or text becomes a new file.
- A trash view lists what is in the trash with its original place and
  restores it there, creating a missing folder and asking when the name is
  taken. It opens from the command list (F1) and the drive menu. On Windows
  and Linux it shows the whole system trash; on macOS it shows what ncrs
  moved there, and "Open the trash in the Finder" covers the rest. The App
  Store build offers only "Open the trash in the Finder" for now.
- Cmd+Z / Ctrl+Z restores the last deletion, and the notice after a delete
  offers it.

### Changed

- Cmd+C / Ctrl+C copies the selected files to the clipboard. A running job
  stops with Esc (on macOS also Ctrl+C). The path is copied with
  Option+Cmd+C, the name with Ctrl+Cmd+C (Ctrl+Shift+C elsewhere).
- On macOS outside the App Store build, ncrs records what it moves to the
  trash, so the Finder's "Put Back" no longer works for those items; restore
  them in ncrs instead.
- The primary button is green again in the Cosmic preset.

### Fixed

- Archives made on macOS no longer list their `__MACOSX` folder and `._`
  files.
- A VS Code theme picked in the App Store build keeps the colours of the
  file it includes after a restart.

## [1.0.0] — 2026-10-29

### Added

- Hermes explains itself on its first start: a setup card shows inbox,
  reading, rules and filing as a small animation and asks for the inbox, the
  filing location and the protection in three steps, with the AI model as an
  optional download.
- An overview page is the first Hermes page and the one place for folders,
  text recognition, the AI model, load, the default filing pattern and
  protection. A plain index can be encrypted later ("Encrypt now"), and
  "Start over" removes only the index and its key, keeping the folders.
- Every review entry without a rule starts with a default filing pattern,
  `{year}/{year}{month}{day}_{sender}_{number}`, with fallbacks for a missing
  sender or number, and shows where the document would go. Nothing is filed
  before it is confirmed.
- The AI model download shows its progress and a finished or installed
  state, and switches AI on. Switching AI rebuilds Hermes in the background.

### Changed

- Dracula is the default look; `cosmic` stays one setting away. Primary
  buttons take the preset's border colour.
- Settings keep only "Hermes on", a button to the overview and a folded
  "Advanced" section. Folder roles can be set before any location exists,
  and the settings speak of inbox, filing location and archive.
- The AI is told that the sender is who issued the document; a sender that
  is the user's own name is left empty.
- Menus and the command list wrap around at their ends. "Process again" says
  what it does and what came of it.
- On macOS the system reads scans, so the text recognition download is not
  offered there.
- A folder the sandbox blocks says so and a click opens the folder dialog
  there. Panels are read again when the window gets the focus back, a double
  click opens a row, and a theme can be installed from an https link.

### Fixed

- The app kept several cores busy after its first background job: the
  progress stream woke itself on an empty channel.

## [0.9.1] — 2026-10-28

### Added

- The release publishes a sandboxed macOS app next to the normal one
  (`ncrs-sandbox-<target>.app.zip`). It is the build with the `sandbox`
  feature and the bundle ID `dev.cosmicdrift.ncrs.sandbox`, signed with the
  Developer ID and the App Sandbox entitlements of
  `packaging/macos/sandbox.entitlements`. The pull request build packs and
  ad-hoc signs it.
- A real release tag (no pre-release) uploads a universal App Store build to
  App Store Connect once the GitHub release is published: bundle ID
  `dev.cosmicdrift.ncrs`, the sandbox entitlements plus application and team
  identifier, the provisioning profile embedded, signed with Apple
  Distribution, the `.pkg` signed with the installer certificate. Without the
  MAS secrets the step is skipped. The pull request build packs and ad-hoc
  signs it with a placeholder profile.

### Changed

- The app icon is redrawn in the colours of the Dracula preset, with thicker
  panel frames and rows on a pixel grid so it stays readable at 16 and 32 px.
  `scripts/icon.sh` rebuilds the PNG, the window icon, the `.icns` and the
  Linux icons from `assets/icon.svg`.

## [0.9.0] — 2026-10-28

### Added

- About dialog: the macOS app menu entry "About ncrs" and the command list
  (`F1`) show the version, the license and the repository, and open the file
  with the licenses of the third-party libraries.
- The README lists timings for 100,000 files: opening, sorting, searching by name
  and by content, copying and tagging, with the machine they were measured on
  and the known limits.
- An index from 0.6.0 or later opens and is migrated, and a failed migration
  leaves the index file as it was and says which step failed.
- The release opens the pull request that bumps the Homebrew cask in
  `CosmicDriftGameStudio/homebrew-ncrs`, with the version and both hashes;
  it is merged there by hand. Without the `HOMEBREW_TAP_TOKEN` secret the
  step is skipped.
- Archives can be written: `Alt`+`F5` packs the selection into a new zip, tar,
  tar.gz, tar.zst or 7z archive in the other panel, `F5` into an open archive
  adds files, and `F8` in one deletes entries. The archive is rewritten into a
  temporary file and replaced only on success; `Ctrl`+`C` leaves it as it was.

### Changed

- Hermes is marked as a beta in its sidebar, the settings and the command list
  (`F1`); the README says what that means.
- The config `version` can be 1 or newer: a file without it is version 1,
  older versions stay readable, and a file from a newer ncrs is refused with
  an error that names its version instead of being half understood. The state
  file of a newer ncrs is left alone: ncrs starts with the defaults and does
  not save over it. Example configs of 0.3.0, 0.5.0 and 0.7.0 are tested to
  keep loading.

## [0.8.0] — 2026-10-28

### Added

- Quick Open (`Cmd`+`P`, `Ctrl`+`P`) also finds documents by their content
  when Hermes has an index: a "Documents" section below the file name hits
  lists up to five documents, including text read from PDFs and by OCR, with
  the file name, its folder and a PDF or OCR mark. `Enter` puts the panel
  cursor on the file. The name hits stay on top and appear at once; the text
  search runs apart and never moves them. A `>` first switches to the command
  list, settings included.
- Keyboard shortcuts dialog (`Cmd`+`K`, `Ctrl`+`K` on Linux and Windows, also in
  the command list): every action with its group and keys. Search by name or by
  pressing a key; `Enter` records a new key, a second key can be added, `Del`
  removes one, `Shift`+`Del` resets the action, and "Reset all" asks first. A key
  another action holds is shown before anything is saved and only taken when
  confirmed. Changes apply at once and write only the changed `[keys]` lines,
  keeping the rest of the config and its comments. A config that already gives
  `primary+k` to another action keeps it.
- The settings tab covers the whole config, so the App Store build, whose
  `config.toml` sits in the sandbox container, needs no file editing. New pages
  Programs (viewer and editor, typed or chosen with a file dialog; the store
  build takes apps only) and Keyboard shortcuts (opens the dialog). Appearance
  gains every `[theme]` color with a swatch and the contrast warning at its
  row, and a VS Code theme file to choose or remove. Hermes gains the AI
  provider with threads, or endpoint and model name for an own server. A typed
  value is saved with `Enter`, or when the page changes or the tab closes. A
  value that would not load is shown at its row and never written, and the page
  stays; a config with an error still opens the tab and names the line.
- The command list (`Cmd`+`Shift`+`P`) also finds every settings page ("Settings:
  Programs") and every single setting ("Viewer (F3)", "Accent", "AI provider").
  Running a hit opens the settings tab on that page with the row in view and
  highlighted. They are listed under "Settings" after the commands and only
  while something is typed.
- 7z archives (`.7z`) open like the other archives, with LZMA, LZMA2, deflate
  and the BCJ filters; the same name rules and read-only limits apply. An
  encrypted 7z (content or file list) is refused with a message ("This archive
  is encrypted; ncrs cannot open it yet") instead of a read error, and so is
  one that needs more than 256 MB of memory to unpack.
- Archives open like folders: `Enter` on a `.zip`, `.tar`, `.tar.gz`/`.tgz` or
  `.tar.zst`/`.tzst` lists its content in the panel, `..` leaves it with the
  cursor on the archive. `F5` copies entries out through the copy queue and the
  conflict dialog; they are unpacked into a hidden folder in the target and
  only then renamed into place, so a cancel or a broken archive leaves nothing
  half-written. Entries with `..`, absolute paths or drive prefixes, links and
  special files are left out and counted in the status bar. Archives are
  read-only for now: `F4`, `F6`, `F7`, `Shift+F4`, `F8`, search and Quick
  Open say so instead of acting, and an archive cannot be a copy target yet. A
  panel inside an archive is remembered as the folder holding it, with the
  cursor on the archive.
- `F3` views a file inside a zip, tar or 7z archive: it is unpacked into a
  temporary copy, and the viewer opens that copy. On macOS and Linux the copy
  and its folders can only be read by you; on Windows that rests on the access
  rights of the cache folder, and in portable mode they are as open as the
  `data` folder is. The copies live in the cache folder
  (`~/Library/Caches/ncrs/view` on macOS, `$XDG_CACHE_HOME/ncrs/view` or
  `~/.cache/ncrs/view` on Linux,
  `%LOCALAPPDATA%\ncrs\view` on Windows, `data/view` in portable mode). They
  are removed once no panel shows the archive any more and when ncrs quits, and
  what a crash left behind is removed at the next start. The unpacking is a job
  in the status bar that `Esc` or `Ctrl`+`C` stops; while another job runs,
  `F3` says so and unpacks nothing. A slow viewer may find its copy gone when
  you leave the archive right away. `F4` stays refused, as an edit would be
  lost with the copy.
- SFTP servers open like folders. "Connect to server…" (command list; there is
  also "Disconnect server"), a server saved in the drive menu, or an
  `sftp://user@host[:port]/path` address in the path field connect with a
  password; no key files, no ssh-agent. The host key is checked before the
  password is sent: an unknown server shows its SHA256 fingerprint and is only
  trusted when you say so (the key goes to a `known_hosts` of ncrs's own next to
  the index, never to `~/.ssh/known_hosts`, which is only read), a changed or
  revoked key is refused. "Remember password in the keychain" keeps the password
  in the system credential store, one entry per server, never in a file.
  Browsing, `F3` (a temporary copy only you can read) and `F5` in both directions
  through the copy queue and the conflict dialog work on a server; everything
  that would change something there, the command line, search and Quick Open say
  so instead. Saved servers are `[[servers]]` entries in `config.toml` (`name`,
  `host`, `port`, `user`, `path`; no password) and a Servers page in the settings
  tab, whose "Remove" forgets the password too. Servers are never written to
  `state.toml`. Not in this version: moving to or from a server, copying between
  servers, search, Quick Open and Hermes on a server, `F4`, `F6`, `F7`, `F8`,
  rename and new file on a server, key and ssh-agent login, servers that offer
  only RSA host keys, `@cert-authority` and wildcard patterns in `known_hosts`,
  `ssh_config` and ProxyJump, resuming and parallel transfers, counting ahead and
  conflict counts for copies to or from a server, permissions and modification
  time of uploaded files, atomic replacement of a file on the server, links on a
  server (shown, but `F3` and `F5` on one fail with a note and links inside a
  folder are skipped). The copy for `F3` is readable by you only on macOS and
  Linux. After a lost connection a hidden `.ncrs-partial-…` file of an upload can
  stay on the server. A remembered password the server no longer accepts is
  removed from the keychain; the App Store build uses the keychain service
  `ncrs-appstore-sftp` and so never touches the entries of an installed ncrs.
  The server is asked for the key type on record first; a key of another type
  than the one on record is refused like a changed key, and a `known_hosts` that
  cannot be read leaves an unknown server unchecked. The App Store build needs
  the `network.client` entitlement for this, which comes with the sandbox
  build.
- Groundwork for the Mac App Store build, behind the `sandbox` cargo feature
  that no release uses yet; normal builds are unchanged. Inside the App Sandbox
  the start folder and the drive menu use the real home folder instead of the
  container, `~` in the config means the real home, folder grants are kept as
  security-scoped bookmarks and restored at every start, the index key lives
  under its own keychain service, and delete goes to the trash through the file
  manager. At the start the app asks to allow the home folder as long as it
  cannot be read; "Grant folder access…" in the command list adds more.
- `F3` and `F4` treat more launcher file types as executable: installers and
  packages (`.pkg`, `.msix`, `.deb`, `.rpm`), shortcuts and location files
  (`.webloc`, `.inetloc`, `.appref-ms`), help files (`.chm`, `.hlp`) and the
  like. They go to the editor or are refused instead of being run. A name that
  ends in dots or spaces (`evil.exe.`) is judged without them, and Windows
  refuses such names inside archives.

## [0.7.0] — 2026-10-27

### Added

- Back and forward through each panel's folder history (`Alt`+`←`/`→`, also
  `Cmd`+`[`/`]` on macOS) and favourite folders (`Ctrl`+`D`, `Cmd`+`D` on macOS,
  adds the active folder; they are listed below the drives in `Alt`+`F1`/`F2`,
  `Del`, `⌫` on macOS, removes one). History and favourites are remembered across restarts;
  rebindable as `history_back`, `history_forward`, `add_favourite`,
  `remove_favourite`, `favourites`. A config that already gives one of the new
  default keys (these and `Shift+F4`) to another action keeps it; the new
  action only loses that key.
- ncrs remembers both panels' folders, their sort, the cursor row, the active
  panel and the window size across restarts in `state.toml` next to the index.
  A folder that is gone opens its nearest existing parent; a missing or broken file means the
  defaults.
- `Shift+F4` asks for a name, creates an empty file in the active panel's folder
  and opens it in the editor like `F4`, with the cursor on it; an existing name
  is never overwritten. Rebindable as `new_file`, also in the command list.
- Command line below the panels (`F2`): `cd` changes the active panel's folder,
  any other line runs in the folder of the active panel through `$SHELL` (`cmd`
  on Windows), and the status bar shows its exit status once it ends. `↑`/`↓`
  walk the commands of this session; `Esc` or `F2` goes back to the panels.
  There is no output view yet. A config that already gives bare `F2` to another
  action keeps it; the command line then has no key and is in the command list.

### Fixed

- `THIRD_PARTY_LICENSES.html` now carries the license of the Lucide icons
  compiled into ncrs.

## [0.6.0] — 2026-10-26

### Added

- Linux packages: each release has a `.deb` (Debian, Ubuntu) and an `.rpm`
  (Fedora, openSUSE) for x86_64 and aarch64. They install the libraries ncrs
  needs and put ncrs into the application menu.

### Fixed

- PDFs were not read when ncrs was started through a symbolic link, as winget
  does: the PDF library is now looked up next to the real executable.

## [0.5.0] — 2026-10-26

### Added

- Saved queries (Inquiries): searches over your documents by year, tax
  context, kind, tags and full text, saved under a name. Running one only
  looks. Exporting copies the files it found into a folder you choose, next
  to a CSV with their fields; files with the same name get a number, and the
  CSV lists the name each was exported as. Nothing is moved, deleted or
  overwritten. Open it with Cmd+Shift+A (Ctrl+Shift+A elsewhere) or from the
  command list.
- Review list (Pending): the documents the rules could not file are listed
  with their fields, which you can correct. Confirming files the document
  with the pattern of its rule (or one you enter), journaled like every move
  and without overwriting anything; a taken place keeps it in the list. A
  confirmed document can become a rule for its sender in one step. Open it
  with Cmd+Shift+V (Ctrl+Shift+V elsewhere) or from the command list.
- Inbox documents are now filed on their own: when the rules have found a
  place for a document it is marked as planned, and a filing job moves it to
  the archive marked as the target (it also runs once when ncrs starts). The
  place is worked out again from the current rules, so a changed rule counts.
  Nothing is overwritten or deleted: if the place is taken, or no rule places
  the document any more, it goes to the review list instead, and a file that
  was edited in the meantime is taken in again. Each move is journaled, so a
  run that was cut off is settled the next time ncrs starts, and Escape stops
  the job between two files; the documents not yet moved stay planned and are
  filed by the next job.
- Reorganisation plan (Inventory): a view that shows how your document
  folders could be tidied up, without changing anything. Entries are grouped
  as duplicates, filed in the wrong folder, year does not match, name differs,
  and what cannot be done, each with its current path, the proposed path and
  the reason, plus a before and after tree of the folders the selection
  touches. You select entries one by one or a whole group; entries that rest
  on a rule you have not confirmed start unselected. Open it with Cmd+Shift+I
  (Ctrl+Shift+I elsewhere) or from the command list. Enter now carries out
  the selected entries: each file is checked against the plan, never
  overwrites anything and is never deleted, and the run can be stopped with
  Escape between two files. Every step is journaled, so "Undo last
  reorganisation" (command list, with the small name Rewind) moves the files
  back and removes the folders the run created if they are empty. A run that
  was interrupted is settled the next time the index opens. Moves across
  drives copy to a temporary name first, compare the copy with the original
  and only then remove the original.
- Rule suggestions (Requisitions): ncrs looks at how your records are
  already filed and suggests rules from it, such as "text contains Company A
  Ltd goes to Insurance". Each suggestion shows how many documents in its
  folder and elsewhere contain the text, and which ones. You confirm, edit or
  discard it; a suggestion does nothing until it is confirmed, and a
  discarded one is not suggested again. Open it with Cmd+Shift+R
  (Ctrl+Shift+R elsewhere) or from the command list.
- Text files (`.txt`, `.md`) and Word and OpenDocument texts (`.docx`,
  `.odt`) are now read too, so their text is stored with the document and can
  be searched. No office installation is needed. A broken file shows an error
  on the status page; very large files are cut off, so a crafted file cannot
  fill the memory.

- A small AI model (Qwen3 0.6B, Apache-2.0) that runs inside the app and fills
  in the fields the rules left open, without sending a document anywhere. The
  first time filing is ready with the AI turned on, the app asks before it
  downloads the 640 MB file from huggingface.co. It checks the file before use
  and continues an interrupted download where it stopped. `[modules.filing.ai]`
  picks this model or an HTTP endpoint on this machine. The app now needs macOS
  10.15 or later on Intel Macs.
- The groundwork for letting an AI fill in the fields the rules left open
  (sender, kind, date, number, amount). There is an interface for such a
  provider that can only return field values, a step in the processing that
  uses it, and a provider for servers that speak the common chat API, which
  asks for your consent before a document leaves this machine. No provider
  is switched on in the app yet, so nothing changes for you today, and
  nothing is sent anywhere.
- On macOS, scanned pages are now read with the text recognition built into
  the system (Apple Vision), which needs no download. If it fails, the ocrs
  models are used when they have been downloaded.
- Scanned pages are now read with text recognition (the ocrs project). The
  two model files it needs are not part of ncrs: the command "Download text
  recognition models…" shows the server, the files with their size and
  checksum and the folder first, and downloads them only when you press
  Download. Each file is checked before it is used. Without the models a scan
  has no text and goes to the review list, as before.
- The release archives and the macOS app now contain the PDF library
  (pdfium), and the install scripts put it next to the program, so ncrs reads
  PDFs without any extra install.
- PDFs are now read: the text of a PDF is stored with the document and can
  be searched. A PDF without text, such as a scan, is prepared as page
  images so a later step can recognise its text. This needs the PDF library
  (pdfium), which sits next to the program; without it each PDF shows
  an error on the status page and is tried again on the next start.
- Rules now decide where a new document would be filed. A rule can match on
  words in the text (any case) or on a pattern, and can read the date, the
  number and the amount out of the text; the filing pattern turns them into a
  folder and file name, for example `{year}/{date}_{sender}_{number}.pdf`.
  Whatever a document says is cleaned first, so its text can never send a file
  outside the archive. A document that no confirmed rule fits, or that lacks a
  value the pattern needs, goes to the review list with the reason. Nothing is
  moved yet.
- The Lab is now one grouped command list (File, Edit, View, Go, Search,
  Filing, Help). Each command shows its plain name first and the playful name
  dimmed after it; type the start of any word of either to find it, so "se"
  finds "Search in files" but no longer "Sort by size". With an empty field,
  the commands you ran last in this session come first.
- On macOS the menu bar now holds all commands, in the same groups as the
  Lab, each with its plain name first and the playful name after it in
  brackets, and with its key as the keymap defines it (`[keys]` included).
  Choosing an entry does what the Lab entry does. Entries that cannot run in
  the search view are greyed out, and everything except Quit is off while a
  dialog is open so that its keys reach the dialog. Switching the language renames the
  entries. Keys without `Cmd` or `Ctrl` that are not function keys, like
  `Enter` or `Space`, are not shown in the menu so they keep working in text
  fields. On Linux, and for now on Windows, the Lab (`F1`) is the menu.
- The paths of the two panels now sit in the title bar as tabs, one per
  panel, with the active one lit; click a tab to switch to that panel. Paths
  start with `~` under your home folder and are cut in the middle when they do
  not fit, so the last folder stays visible. The right end of the bar shows a
  Hermes chip (state and files per minute; click it to open the Inspection;
  hidden while Hermes is off) and the Lab button with its key. Drag an empty
  part of the bar to move the window, double-click it to zoom or maximize. On
  macOS the bar sits behind the traffic lights; on Windows and Linux the
  window has no system frame any more: the bar carries minimize, maximize and
  close, and the window edges resize.
- Hermes column: a column in the file panels that shows what Hermes made of
  each file (waiting, being read, filed, waiting for you, failed, left out)
  and, for a folder, how many documents lie in it and below it. The line at
  the bottom says why and where the closest rule would file it. Quick fix
  (Cmd+. / Ctrl+.) opens the document that waits for you and lets you fill in
  what is missing. The context menu has a Hermes entry with a submenu, and
  every action is also in the command list: hand a file to the inbox, process
  it again (Cmd+Shift+H / Ctrl+Shift+H), make a folder an inbox, filing
  location or archive, show it in the Inspection, and leave a file or folder
  out of Hermes and take it back. A file that is left out is never read, filed
  or moved; processing again never moves a filed document.

### Changed

- Document kinds such as invoice or receipt are shown in the language of the
  interface (Rechnung, Beleg ...) in the review list, the quick fix and saved
  queries; kinds you wrote yourself stay as they are, and nothing stored
  changes.
- Hermes says what it is doing. The status bar shows whether it runs and how
  many documents are being read, waiting, waiting for you or failed, in red
  when something is wrong; a click opens the Inspection, which starts with one
  plain sentence about where things stand. When the PDF library is missing,
  one notice says so and the PDFs wait instead of each landing in the review
  list; the review list names the real reason, such as no text read. Long
  names in lists are cut with "…", the lists scroll with the mouse wheel and
  trackpad, and Left and Right move between a card's sidebar and its page.
- In the saved queries page, Left in an empty field moves to the sidebar.
- A file whose error was followed by a successful run no longer stays marked
  as failed in the Hermes column.
- Every dialog now uses the same frame in one of three sizes: a title with a
  "×" to close, the content, a line with the keys that work, and the buttons
  at the bottom right with Cancel first. Esc closes every dialog that can be
  left safely, also the Inspection and a filing card that offers "Not now";
  the recovery key card and running jobs keep their own way out. Long names
  are shortened in the middle so the start and the extension stay visible.

## [0.4.0] — 2026-10-24

### Added

- "Fetch color theme…" in the command palette downloads a VS Code color theme
  from Open VSX by extension ID or link, installs it next to the config file
  with its license, switches it on at once and shows the license. The only
  network access of ncrs, and only after you ask for it.
- `vscode = "<path>"` in `[theme]` takes the colors of a VS Code color theme
  file, under the roles written in the config. If the file cannot be used,
  ncrs starts with the preset and says why in the status bar.
- A `dracula` color preset (`preset = "dracula"` in `[theme]`), using the colors
  of the [Dracula theme](https://draculatheme.com), MIT License, Copyright (c)
  Dracula Theme.
- Playful names, each with its plain description next to it: the command
  palette is the Lab, Quick Open the Dark Matter Drive, the search the
  Smell-o-scope, the drive menu Planets, the file exists dialog a Time paradox,
  tagging stamps, and the trash dialog says "Off to the garbage ball". The
  function key bar, the context menu and the config names are unchanged.
- The command palette also finds an entry by its old name or its config name,
  e.g. "quick open" or "drive menu".
- A separate portable Windows ZIP (`ncrs-x86_64-pc-windows-msvc-portable.zip`)
  with a `data` folder. A `data` folder next to the executable holds
  `config.toml` and `index.db` instead of the usual locations, everywhere except
  in a macOS `.app` bundle. The index key of a portable copy is stored per data
  folder in the credential store, through an ID in `data/key-id`, so moving the
  folder keeps it.
- `F1` opens the command palette, as in VS Code; the function key bar shows
  it as "Commands".
- The filing setup asks in plain words: one section for the Tubes folders
  where new documents arrive and one for the folders where you keep your
  documents. "Add folder…" opens the system folder dialog, a folder already in
  the list is not added twice, and from two document folders on you choose the
  Central Filing. After saving, the card closes and the status bar says how to
  open the Inspection.
- Release archives and the macOS app include `THIRD_PARTY_LICENSES.html`: the
  licenses and copyright notices of every dependency built into ncrs, and of
  the embedded Fira Sans font.

### Changed

- The NC-rs bar at the top is gone (the window title names the app);
  confirmations show at the right of the status bar. In `classic` they are
  bright green, and a `[theme]` whose `success` or `error` is hard to read on
  the status bar is reported.
- The card with the master key of a new encrypted index is titled "Your master
  key" and points at the highlighted block you type to confirm you saved it.
- The Inspection labels what waits as "Pending", names its steps Intake and
  Pending, and shows "after the first full minute" for throughput and time
  left until a full minute has been measured.
- The tag star stays readable on tagged rows in every color preset and with
  your own `[theme]` colors; the `cosmic` and `dracula` presets keep the text
  on tagged rows and on the title bars readable when `tagged` or `bar` change.
- The `cosmic` color preset is the new default, a calm, almost neutral dark
  grey with muted accents. To keep the earlier look, write `[theme]` with
  `preset = "default"` in the config.
- The filing module is called Hermes in the app: Tubes (inbox), Central Filing
  (target archive), Records (other archives), the Inspection (status page),
  Pending (review list) and the load levels "By the book", "Business as usual"
  and "Grade 36" come with a plain explanation next to them. The config keys
  and values stay as they are.
- A `[keys]` section that binds `F1` to another action now reports that `F1`
  belongs to `command_palette`. Give it other keys, e.g.
  `command_palette = ["primary+shift+p"]`, to keep your binding.

## [0.3.0] — 2026-10-17

### Added

- Quick Open: `Cmd`+`P` (`Ctrl`+`P` on Linux and Windows, `quick_open` in
  `[keys]`) opens a box in which a few letters of a path find a file below the
  active panel's directory (`cfgrs` finds `src/config.rs`), hidden files
  included, up to 250,000 files. `↑`/`↓` pick a hit, `Enter` shows it in the
  active panel with the cursor on it, `Esc` closes the box.
- Search in the panel, the way VS Code does it: `Alt`+`F7` or `Cmd`+`Shift`+`F`
  (`Ctrl`+`Shift`+`F` on Linux and Windows, `search` in `[keys]`) replaces the
  active panel with a search below its directory. It runs as you type, and a new
  input stops the search still running. **Aa**, **ab** and **.\*** switch on
  case, whole words and regular expressions; **Files** and **Exclude** take
  `;`-separated patterns, and **Files** without a search text is a name search.
  Results are grouped by file and can be folded, with the line number and the
  match highlighted; an invalid pattern or expression is shown in place.
  `Enter` on a file shows it in the other panel, `Enter` on a line opens the
  editor at that line. Files are tagged as in the panel (`Insert`, `Space`,
  `*`); `F5`, `F6` and `F8` act on the tagged files, else on the file under the
  cursor, and the function key bar shows only what works there. `Alt`+`C`,
  `Alt`+`W` and `Alt`+`R` (`search_case`, `search_whole_word`, `search_regex`)
  switch the three options from the keyboard. They only count inside the
  search, so a config file that gives `alt+c`, `alt+w` or `alt+r` to an action
  that only works in the panel, such as `mkdir`, keeps working. They cannot
  take the keys the search uses itself: `Enter`, the arrows, `PageUp`,
  `PageDown`, `Home` and `End`. `Esc` brings the panel back and keeps the
  fields for the next search.
- `{path}` and `{line}` in the `[open]` programs: `edit = ["code", "--goto",
  "{path}:{line}"]` opens a search result at its line. Without `{path}` the file
  is still added as the last argument.
- Start language from the config file: `lang = "en"` or `lang = "de"` at the top
  level. Without it the start language stays English. `F9` still switches the
  language for the running session only; nothing is written back to the file.
  Any other value is an error with the line that names the allowed ones, handled
  like any other config error.
- Colors from the config file: `[theme]` picks a palette with
  `preset = "default"` or `"classic"` (classic blue) and changes single
  roles on top of it as `"#rrggbb"` or `"#rgb"`:

  ```toml
  [theme]
  preset = "classic"
  directory = "#ffff55"
  tagged = "#a50"
  ```

  The roles are `background`, `panel`, `text`, `dim_text`, `directory`, `cursor`,
  `cursor_text`, `tagged`, `border`, `bar`, `bar_inactive`, `status_bar`,
  `dialog`, `menu`, `accent`, `success` and `error`. Without `[theme]` nothing
  changes. An unknown role or preset and an invalid color are errors with the
  line; a color that leaves text below 3:1 contrast is applied, and the status
  bar names the pair and the line until `Esc`.
- Keys from the config file: `[keys]` gives an action one key or a list of keys
  (`copy = "F2"`, `quit = ["F10", "primary+q"]`, `delete_permanently = []`),
  with `primary` for `Cmd` on macOS and `Ctrl` elsewhere. Actions not listed
  keep their keys. The function key bar, the context menu and the status
  messages that name a key follow the keys in effect. One key on two actions,
  an unknown action or key, `Escape`, and bare letters or digits (type-ahead)
  are errors with the line, handled like any other config error.
- A config file (TOML) at `~/.config/ncrs/config.toml` (macOS, Linux; Linux
  honours `$XDG_CONFIG_HOME`) or `%APPDATA%\ncrs\config.toml` (Windows). `[open]`
  sets the programs for `F3` (`view`) and `F4` (`edit`, also used for files that
  could run); without it the system programs apply. A missing file is fine; an
  invalid one is ignored as a whole, with the file and line shown in the status
  bar until `Esc` dismisses it.
- Confirmations such as "Path copied" now show on the right of the title bar with
  a green check mark and go away after three seconds; failures stay red in the
  status bar.
- The path in the status bar can be edited: click it, type or paste a path and
  press `Enter` (a folder opens in the active panel, a file is shown in its
  folder; `~` is the home directory, `.` and `..` are folded without following
  links; a path that is missing or unreadable is reported and the field stays
  open). `Esc`, `Tab` or a click elsewhere puts the current path back and the
  keys go to the panel again; `Cmd`+`Q` / `Ctrl`+`Q` and `F10` still quit. The
  icon next to it copies the panel's folder path.
- Type-ahead: typing a letter or digit jumps to the first entry whose name starts
  with it, ignoring case; a character typed within a second extends the prefix.
- Copy the path or the name of the selection to the clipboard: `Option`+`Cmd`+`C`
  / `Ctrl`+`Alt`+`C` for the path, `Ctrl`+`Cmd`+`C` / `Ctrl`+`Shift`+`C` for the
  name.
- A context menu on the panel rows, as in Zed: right click (`Ctrl`+click on a
  Mac), `Shift`+`F10`, or a tap of `Option` on its own. It offers the existing
  actions with their keys, acts on the tagged rows like `F5` and `F8`, and
  greys out what does not apply, for example View on a folder.
- Sort a panel by clicking Name, Size or Modified (a second click reverses it,
  ▲ / ▼ marks the column) or with `Ctrl`+`F3` / `F5` / `F6` (name / modified /
  size; on a Mac `Cmd`+`1` / `3` / `2`, as the system takes the `Ctrl` chords).
  Each panel has its own order, kept across reloads and folder changes; `..`
  and folders stay on top.

### Changed

- The context menu is darker, and its keys and greyed-out entries are easier to
  read.

## [0.2.2] — 2026-10-02

### Fixed

- The drive menu hides mounts the Finder hides (temporary disk images and
  other helper mounts), instead of listing every entry of `/Volumes`.
  macFUSE mounts name their origin, e.g. `UzeN1wWoFdWU (Cryptomator)`.
- After a delete, move or other reload of the same folder, the cursor stays
  where it was (on the next file when its own is gone) instead of jumping to
  the top of the list.

## [0.2.1] — 2026-10-02

### Added

- macOS: a notarized `ncrs.app` (`ncrs-<target>.app.zip`) with an app icon, so
  ncrs shows up in Applications, Launchpad and the Dock. The Homebrew cask
  installs it and keeps `ncrs` on the `PATH`.
- A window icon on Linux and Windows.
- Alt+F1 and Alt+F2 (Option on macOS) open a drive menu for the left or right
  panel, listing the places of the Finder sidebar: the system volume, home,
  iCloud Drive and mounted volumes (macOS), mounts under `/media`,
  `/run/media` and `/mnt` (Linux), drive letters (Windows). Arrows, Home and
  End move, Enter or a click goes there, Escape closes. Listing never touches
  a mount, so a dead network share cannot freeze it.
- The mouse wheel and the trackpad scroll the panel under the pointer. The
  cursor stays while it is in view and is held at the edge otherwise. A
  dialog or the drive menu keeps the panels behind it still.
- Cmd+Up and Cmd+Down page through the active panel (Ctrl on Linux and
  Windows), next to PageUp and PageDown.

### Changed

- Quit is `F10` or `Cmd`+`Q` (`Ctrl`+`Q` on Linux and Windows); a bare `Q` no
  longer quits and takes part in type-ahead like any other letter.
- Started from Finder (working directory `/`), the left panel opens in `$HOME`.
- ncrs is described as a dual-panel file manager in the classic style.

## [0.2.0] — 2026-10-02

The file operations: copy, move, delete, view and edit.

### Added

- F5 copies and F6 moves into the other panel, as a job in a queue with a
  progress line. Ctrl+C or Escape stops it. The window stays usable while it
  runs.
- When the target already exists, a dialog asks: overwrite, keep or cancel,
  optionally for all files. Overwrite builds the copy next to the target and
  swaps it in at the end, so a failed copy leaves the old target in place.
- Move renames where it can and copies only across devices. Copying a
  directory into itself, a path onto itself and special files (FIFOs,
  sockets, devices) is refused. Copies lose setuid, setgid and sticky bits;
  symlinks are copied as links.
- F8 moves to the trash. Shift+F8 deletes for good, behind a warning that
  names the entries and is confirmed only by a second Shift+F8 or a
  deliberate Enter on the delete button. A failing trash never falls back to
  a permanent delete.
- F3 views and F4 edits the file under the cursor in the system's program.
  A file that could run (exec bit, or an extension such as `.app`,
  `.command`, `.exe`, `.bat`) opens in the text editor on macOS and Windows
  and is refused on Linux.
- A classic-style function key bar at the bottom.
- Tagging with Space and Shift+arrows, and Cmd/Ctrl-click, since Macs have
  no Insert key.
- Dialogs are centred and work from the keyboard: arrows and Tab move the
  focus, Enter presses the focused button, Escape cancels.

### Fixed

- Keys were lost whenever the app state changed, because the keyboard
  subscription was rebuilt with it.
- A held key no longer repeats actions such as F8 or a dialog answer; only
  movement, tagging and typing repeat.
- Ctrl+`*` works on layouts where `*` needs Shift.
- A space can be typed in the F7 directory name.

### Known issues

- F4 does not use `$EDITOR`: the app has no terminal. Configurable programs
  come with the configuration file.
- An aborted copy still finishes the entry it is working on.
- A move across devices loses files created in the source while it runs.

## [0.1.0] — 2026-09-29

First public release. A dual-panel file manager: navigate, select, create a
directory. No file operations yet — copying, moving and deleting are the next
milestone, and the architecture review that precedes them is in
[ARCHITECTURE_REVIEW.md](ARCHITECTURE_REVIEW.md).

### Added

- Two side-by-side panels. The left opens in the working directory, the right
  in `$HOME`, so the two are not the same place on launch.
- Keyboard navigation: arrows, PgUp/PgDn, Home/End, Tab to switch panels,
  Backspace to go up. The directory you came from is re-selected.
- Multi-selection with three distinct states, as in classic dual-panel file managers: cursor,
  tagged with Insert, and both. If anything is tagged an operation applies to
  the tagged rows, otherwise to the row under the cursor.
- Name / Size / Modified columns, directories first, case-insensitive sort,
  `..` as the first row.
- Directory reads run on tokio's blocking pool, so the UI never blocks. A
  result that no longer matches the panel it was requested for is dropped
  rather than shown.
- F7 creates a directory: dialog, background operation, reload of the panel.
  Names that cannot be created are refused while the dialog is still open.
- English and German, switched with F9. Every string carries a translator
  note in `strings.json`; `build.rs` refuses to build a string without usable
  context, so translation never becomes guesswork.
- Configurable rendering by cargo feature: `software-rendering` (no GPU
  needed), `gpu-rendering`, `gpu-with-fallback`. Releases ship the fallback
  build.
- Installers for Linux, macOS and Windows that verify a published SHA-256
  before installing.

### Fixed

- F7 started the directory creation and the panel reload at the same time. A
  reload that won the race showed a panel without the new directory, and the
  selection landed on whatever happened to be there. The reload now runs when
  the creation reports back, which also re-reads after a failure — the name
  may belong to something that appeared meanwhile.
- Directory reads cannot be cancelled, only ignored: the thread on a hanging
  network mount stayed busy. Noted in the review, still open.
- Tags were row positions rather than names, so after a reload a tag could
  point at a different file. Harmless while nothing is deleted yet; tags are
  names now, before file operations make it dangerous.

### Known issues

- No file operations yet: F5, F6 and F8 do nothing.
- Snapshot tests run on macOS only. Font rasterisation differs per platform,
  so pixel references generated on one platform do not hold on another.
- Binaries are published with a SHA-256 checksum but are not signed. The
  checksum detects a damaged download, not a compromised release.
