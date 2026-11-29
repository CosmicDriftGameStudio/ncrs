//! Privat › Rechnungen as the Search board shows it on its right side.

use super::acceptance_b::{local_time, trouble_source, BoardSource};
use ncrs_index::DocumentId;
use ncrs_mail_view::{AccountState, MailItem, Mailbox};
use ncrs_ui_kit::hermes_state::HermesFileState;

pub(in crate::app) const PRIVAT: &str = "privat";
pub(in crate::app) const RECHNUNGEN: &str = "Rechnungen";

/// (sender, subject, month, day, hour, minute, note, amount, folder, unread).
type Row = (
    &'static str,
    &'static str,
    u32,
    u32,
    u32,
    u32,
    &'static str,
    &'static str,
    bool,
);

const ROWS: [Row; 15] = [
    (
        "Stadtwerke Nord",
        "Ihre Abschlagsrechnung Dezember",
        11,
        27,
        14,
        1,
        " 14:02 automatisch",
        "122,00 € · Regel Stadtwerke Nord",
        true,
    ),
    (
        "Stadtwerke Nord",
        "Ihre Abschlagsrechnung November",
        11,
        4,
        8,
        10,
        " mit OK",
        "122,00 € · Regel Stadtwerke Nord",
        false,
    ),
    (
        "Hamburg Wasser",
        "Ihre Abschlagszahlung November",
        11,
        1,
        8,
        0,
        " von Hand",
        "38,00 € ·",
        false,
    ),
    (
        "ARD ZDF Beitragsservice",
        "Zahlungsaufforderung Rundfunkbeitrag",
        10,
        15,
        8,
        0,
        " von Hand",
        "55,08 € ·",
        false,
    ),
    (
        "Stadtwerke Nord",
        "Ihre Abschlagsrechnung Oktober",
        10,
        2,
        8,
        0,
        " von Hand",
        "118,00 € ·",
        false,
    ),
    (
        "HVV",
        "Ihre Rechnung Deutschlandticket Oktober",
        10,
        1,
        8,
        0,
        " von Hand",
        "58,00 € ·",
        false,
    ),
    (
        "Stadtwerke Nord",
        "Ihre Abschlagsrechnung September",
        9,
        3,
        8,
        0,
        " von Hand",
        "118,00 € ·",
        false,
    ),
    (
        "HVV",
        "Ihre Rechnung Deutschlandticket September",
        9,
        1,
        8,
        0,
        " von Hand",
        "58,00 € ·",
        false,
    ),
    (
        "Stadtwerke Nord",
        "Ihre Abschlagsrechnung August",
        8,
        4,
        8,
        0,
        " von Hand",
        "118,00 € ·",
        false,
    ),
    (
        "Hamburg Wasser",
        "Ihre Abschlagszahlung August",
        8,
        1,
        8,
        0,
        " von Hand",
        "38,00 € ·",
        false,
    ),
    (
        "Spotify",
        "Deine Quittung",
        7,
        28,
        8,
        0,
        " von Hand",
        "10,99 € ·",
        false,
    ),
    (
        "ARD ZDF Beitragsservice",
        "Zahlungsaufforderung Rundfunkbeitrag",
        7,
        15,
        8,
        0,
        " von Hand",
        "55,08 € ·",
        false,
    ),
    (
        "Stadtwerke Nord",
        "Ihre Abschlagsrechnung Juli",
        7,
        3,
        8,
        0,
        " von Hand",
        "118,00 € ·",
        false,
    ),
    (
        "HVV",
        "Ihre Rechnung Deutschlandticket Juli",
        7,
        1,
        8,
        0,
        " von Hand",
        "58,00 € ·",
        false,
    ),
    (
        "Stadtwerke Nord",
        "Jahresabrechnung 2025",
        1,
        15,
        8,
        0,
        " von Hand",
        "46,20 € ·",
        false,
    ),
];

/// The Trouble source plus the folder Privat › Rechnungen with the mails of the Search board.
pub(in crate::app) fn search_source() -> BoardSource {
    let mut source = trouble_source();
    source.boxes.push(Mailbox {
        account: PRIVAT.to_owned(),
        account_label: "Privat".to_owned(),
        address: "privat@outlook.de".to_owned(),
        provider: "Outlook".to_owned(),
        folder: RECHNUNGEN.to_owned(),
        folder_label: RECHNUNGEN.to_owned(),
        is_inbox: false,
        total: ROWS.len(),
        unread: 1,
        state: AccountState::Ready,
    });
    for (index, (sender, subject, month, day, hour, minute, note, facts, unread)) in
        ROWS.iter().enumerate()
    {
        let (state, place) = if index == 0 {
            (
                HermesFileState::Filed,
                "2026/2026-11-27 Stadtwerke Nord Abschlag Dezember.pdf",
            )
        } else {
            (HermesFileState::Filed, "2026")
        };
        source.items.push(MailItem {
            id: DocumentId::from_number(100 + index as i64),
            account: PRIVAT.to_owned(),
            account_label: "Privat".to_owned(),
            folder: RECHNUNGEN.to_owned(),
            sender: (*sender).to_owned(),
            subject: (*subject).to_owned(),
            sent_at: Some(local_time(*month, *day, *hour, *minute)),
            unread: *unread,
            answered: false,
            attachments: 1,
            gone_since: None,
            note: (*note).to_owned(),
            detail: format!("Erkannt: Rechnung · {facts} → ~/Documents/Rechnungen/{place}"),
            status: Some(state),
        });
    }
    source
}

const ACCOUNTS: &str = "\
[[mail.account]]
id = \"privat\"
name = \"Privat\"
address = \"privat@outlook.de\"
kind = \"outlook\"
since = \"2y\"
folders = [\"INBOX\", \"Rechnungen\"]

[[mail.account]]
id = \"gmail\"
name = \"Gmail\"
address = \"name.privat@gmail.com\"
kind = \"gmail\"
since = \"2y\"
folders = [\"INBOX\"]

[[mail.account]]
id = \"firma\"
name = \"Firma\"
address = \"rechnungen@firma.example\"
kind = \"imap\"
since = \"2y\"
folders = [\"INBOX\"]

[mail.account.imap]
host = \"mail.firma.example\"
";

/// The accounts the status bar names, read at 14:19 as the boards say.
pub(in crate::app) fn board_accounts(app: &mut crate::app::App) {
    app.mail_accounts = crate::config::from_text(ACCOUNTS)
        .expect("the accounts of the boards")
        .mail_accounts;
    if let Some(state) = app.mail.as_mut() {
        state.synced_at = Some(local_time(11, 27, 14, 19));
    }
}

/// The search of the inset of the Search board: "Zählerwechsel" from Stadtwerke Nord finds nothing.
pub(in crate::app) fn board_search_no_hits(
    home: &std::path::Path,
) -> ncrs_search::view_state::SearchView {
    use ncrs_index::{KindCatalog, Origin};
    use ncrs_search::filters::{FacetValue, SearchFilters};
    let mut search = ncrs_search::view_state::SearchView::new(home.to_path_buf());
    search.in_files = true;
    search.query = "Zählerwechsel".to_owned();
    search.now = local_time(11, 27, 14, 20);
    let mut filters = SearchFilters::new(std::sync::Arc::new(KindCatalog::built_in()));
    filters.toggle(FacetValue::Sender("Stadtwerke Nord".to_owned()));
    filters.ran(Vec::new());
    search.filters = Some(filters);
    search.origin = Origin::All;
    search.mirror_index(12);
    search.mail.ask("Zählerwechsel");
    search.mail_ran(Vec::new());
    search
}
