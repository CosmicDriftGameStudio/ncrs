pub const ROW: f32 = 22.0;
pub const ROW_TALL: f32 = 24.0;
pub const BUTTON: f32 = 24.0;
pub const BUTTON_SMALL: f32 = 18.0;
pub const BUTTON_COMPACT: f32 = 22.0;
pub const HEADER: f32 = 32.0;
pub const FOOTER: f32 = 40.0;
pub const CONTROL_WIDTH: f32 = 260.0;
pub const SIDEBAR_WIDTH: f32 = 200.0;
pub const SIDEBAR_ITEM: f32 = 26.0;
/// The label column of a form and the height of a list box in a dialog.
pub const FORM_LABEL: f32 = 140.0;
pub const LIST_BOX_HEIGHT: f32 = 160.0;
/// A short field or dropdown, and a wide one, beside its label.
pub const FIELD_SHORT: f32 = 160.0;
pub const FIELD_WIDE: f32 = 280.0;
/// The label column of a one-line row (a color) and the width of its hex field.
pub const LINE_LABEL_WIDTH: f32 = 230.0;
pub const HEX_FIELD_WIDTH: f32 = 120.0;
/// The name column of a filing plan.
pub const PLAN_NAME: f32 = 270.0;
/// The side pane of a two-pane page.
pub const SIDE_PANE: f32 = 300.0;
/// The wide detail beside a list, for a question with three buttons (Activity and its rules).
pub const LIST_DETAIL: f32 = 560.0;

/// The main window: the bars across top and bottom, the column titles and
/// the path tabs.
pub const TITLE_BAR: f32 = 34.0;
pub const STATUS_BAR: f32 = 22.0;
pub const FKEY_BAR: f32 = 24.0;
/// The row of numbered favourites under the path tabs.
pub const FAVOURITES_BAR: f32 = 24.0;
/// The bar of a running folder comparison under the favourites bar.
pub const COMPARE_BAR: f32 = 32.0;
pub const COMMAND_LINE: f32 = 24.0;
pub const COLUMN_HEADER: f32 = 22.0;
/// The line of totals under the rows of a file panel.
pub const PANEL_FOOTER: f32 = 22.0;
pub const TAB_WIDTH: f32 = 240.0;
/// The narrowest a title bar tab gets before the tabs scroll.
pub const TAB_MIN_WIDTH: f32 = 140.0;
/// The room of the arrow at each end of scrolling title bar tabs.
pub const TAB_ARROW: f32 = 32.0;
/// The side of a status or folder icon: the line height of a panel row's text.
pub const ICON: f32 = 14.0;
/// The gap between two columns of a list of rows.
pub const COLUMN_GAP: f32 = 12.0;
/// The narrowest a column of a list is dragged to.
pub const COLUMN_MIN: f32 = 40.0;

/// The header of the Git tab and of the repository list, the two pickers in it.
pub const PICKER_HEADER: f32 = 52.0;
/// The room of the bar between two panes that can be dragged, in the layout
/// along the axis of the panes.
pub const SPLITTER: f32 = 9.0;
/// The part of that room the bar draws: a thin line at rest, a purple bar
/// while hovered or dragged.
pub const SPLITTER_BAR: f32 = 5.0;
/// What the middle of three panes in a row keeps at least while the panes at
/// its sides are dragged wider.
pub const MIDDLE_MIN_COLUMNS: f32 = 320.0;
/// The same for panes that lie above each other.
pub const MIDDLE_MIN_ROWS: f32 = 120.0;
/// The detail pane of the Git tab, one and a half side panes.
pub const DETAIL_PANE: f32 = 450.0;
/// A row of the repository list.
pub const REPO_ROW: f32 = 26.0;
/// The dark bar that heads a group of rows.
pub const SECTION_HEAD: f32 = 26.0;
/// The summary head of a page: figure, status line and the line of the progress bar. Fixed, so a
/// popup can be placed under the rows below it and the page does not jump while a job runs.
pub const SUMMARY_HEAD: f32 = 76.0;
/// The label column of the facts of a commit (author, committer, parent, SHA).
pub const FACT_LABEL: f32 = 90.0;
/// A row of a list with ticks (Git clean-up, Repos clean-up).
pub const CHECK_ROW: f32 = 28.0;
/// A row of a check list with a second line, such as the folder of a worktree.
pub const CHECK_ROW_TWO_LINES: f32 = 44.0;
/// The width of the bar that shows how big a row is against the biggest one.
pub const SIZE_BAR_WIDTH: f32 = 120.0;
/// A row of a list of sizes: name and folder on two lines.
pub const SIZE_ROW: f32 = 40.0;
/// The share of the name column in a size row; the name always gets its part of the width.
pub const SIZE_NAME_PORTION: u16 = 10;
/// The share of the reason or the result at the right of a size row.
pub const SIZE_REASON_PORTION: u16 = 8;
/// The shares of name, folder and result in a result row: the name and the folder get the room,
/// the short result words keep the rest.
pub const SIZE_RESULT_NAME_PORTION: u16 = 12;
pub const SIZE_RESULT_FOLDER_PORTION: u16 = 12;
pub const SIZE_RESULT_REASON_PORTION: u16 = 7;
/// The height of the bar that shows how a drive is filled.
pub const STACKED_BAR: f32 = 14.0;
/// The share of the check of a size row; its text wraps instead of being cut.
pub const SIZE_CHECK_PORTION: u16 = 7;
/// The cell of the button at the end of a size row.
pub const SIZE_ACTION_WIDTH: f32 = 150.0;
/// The width of a time or a size column in a log line.
pub const LOG_TIME_WIDTH: f32 = 90.0;
/// The height of the log panel under the result list.
pub const LOG_PANEL_HEIGHT: f32 = 192.0;
/// The column of the key caps in a key list.
pub const KEY_COLUMN: f32 = 90.0;
/// The Hermes chat docked at the right of the Platz tab.
pub const HERMES_DOCK: f32 = 420.0;
/// A row of a mail list: sender and subject, and below them what Hermes did with the mail.
pub const MAIL_ROW: f32 = 44.0;
/// The column of the mail marks (new, answered, attachments) in front of the sender.
pub const MAIL_MARK_COLUMN: f32 = 58.0;
/// The sender column of a mail list: about 23 characters.
pub const MAIL_SENDER_COLUMN: f32 = 200.0;
/// The account column of a mail list.
pub const MAIL_ACCOUNT_COLUMN: f32 = 76.0;
/// The date column of a mail list.
pub const MAIL_DATE_COLUMN: f32 = 96.0;
/// The bar that shows how many of the checked mails a rule fits.
pub const EVIDENCE_BAR: f32 = 120.0;
/// The mark column of a table of agreements (a tick or an empty circle).
pub const MATRIX_MARK: f32 = 22.0;
/// The label column of a table of agreements: about 28 characters.
pub const MATRIX_LABEL: f32 = 250.0;
/// The state column of a table of agreements.
pub const MATRIX_STATE: f32 = 160.0;
/// The column of the button at the end of a row of a table of agreements.
pub const MATRIX_ACTION: f32 = 134.0;
/// The line that says what an action on several repositories came to.
pub const RESULT_BANNER: f32 = 36.0;
/// The strip above a history graph that carries the names over its spikes, and the one below it
/// that carries the times.
pub const GRAPH_NAMES: f32 = 18.0;
pub const GRAPH_AXIS: f32 = 18.0;
/// The strip under the zero line of a graph, for a value with a scale of its own.
pub const GRAPH_BELOW: f32 = 44.0;
/// The history of one program in a table row.
pub const MINI_HISTORY: f32 = 18.0;
/// The room between two core bars, between the two kinds of cores and between two rows of bars.
pub const CORE_GAP: f32 = 5.0;
pub const CORE_KIND_GAP: f32 = 18.0;
pub const CORE_ROW_GAP: f32 = 4.0;
