//! The words of the invented sample data in the screenshot generators: English is
//! the base, German swaps names, notes, senders and tags. Fictional names only.

use ncrs_i18n::Language;

/// One note folder per entry of `notes`: the path below the notes folder without
/// the extension, and the text.
pub struct NotesText {
    pub folders: [&'static str; 3],
    pub opened: &'static str,
    pub notes: &'static [(&'static str, &'static str)],
    pub offer: &'static str,
}

const HEATING_EN: &str = "# Heating service\n\nService every October, Krause Haustechnik, phone 089 1234567.\n\n## Open\n\n- Book the 2026 appointment\n- Invoice 2025 filed, see [invoice-2025-10.pdf](file:///Users/alex/Documents/invoice-2025-10.pdf)\n- Ask about the offer for a new boiler\n\n## Values\n\n- Pressure should be 1.5 bar, measured 1.3 bar\n- Filter last changed 10/2025\n- Next check: **October 2026**\n";

const HEATING_DE: &str = "# Heizungswartung\n\nWartung jeden Oktober, Krause Haustechnik, Telefon 089 1234567.\n\n## Offen\n\n- Termin 2026 buchen\n- Rechnung 2025 abgelegt, siehe [rechnung-2025-10.pdf](file:///Users/alex/Documents/rechnung-2025-10.pdf)\n- Angebot für einen neuen Heizkessel erfragen\n\n## Werte\n\n- Druck sollte 1,5 bar sein, gemessen 1,3 bar\n- Filter zuletzt gewechselt 10/2025\n- Nächste Prüfung: **Oktober 2026**\n";

const NOTES_EN: NotesText = NotesText {
    folders: ["House", "Work", "Travel"],
    opened: "House/Heating service",
    notes: &[
        ("House/Heating service", HEATING_EN),
        ("House/Groceries", "Bread\nMilk\nCoffee\n"),
        ("House/Insurance", "Policy number in the safe.\n"),
        (
            "House/Garden",
            "- Prune the roses in March\n- New fence in spring\n",
        ),
        (
            "House/Internet contract",
            "Runs until 2027-02, notice 3 months.\n",
        ),
        (
            "House/Wifi",
            "Network ncrs-home, password on the router.\n",
        ),
        ("Work/Roadmap", "# Roadmap\n\n- Notes tab\n- Git view\n"),
        (
            "Work/Meeting 2026-10-12",
            "Agenda: release, store pictures.\n",
        ),
        ("Work/Ideas", "- something small\n"),
        (
            "Work/Interview questions",
            "1. Why this team?\n2. What did you build?\n",
        ),
        ("Work/Expenses", "Train 48 EUR, hotel 210 EUR.\n"),
        ("Travel/Italy in May", "Check the heating of the hotel.\n"),
        (
            "Travel/Packing list",
            "- passport\n- charger\n- umbrella\n",
        ),
        (
            "Travel/Train tickets",
            "Booked, see the PDF in Downloads.\n",
        ),
        (
            "Travel/Lisbon",
            "Tram 28, pastel de nata, the viewpoints.\n",
        ),
        ("Books", "- The Dispossessed\n- Piranesi\n"),
        ("Gift ideas", "Ceramic cup for Anna.\n"),
        (
            "Recipes",
            "Pasta e ceci: chickpeas, rosemary, tomato.\n",
        ),
    ],
    offer: "---\nfile: /Users/alex/Documents/House/Offer-Vaillant.pdf\n---\nOffer valid until 31 December, heating with installation 14,800 EUR.\n",
};

const NOTES_DE: NotesText = NotesText {
    folders: ["Haus", "Arbeit", "Reisen"],
    opened: "Haus/Heizungswartung",
    notes: &[
        ("Haus/Heizungswartung", HEATING_DE),
        ("Haus/Einkaufsliste", "Brot\nMilch\nKaffee\n"),
        ("Haus/Versicherung", "Policennummer im Safe.\n"),
        (
            "Haus/Garten",
            "- Rosen im März schneiden\n- Neuer Zaun im Frühjahr\n",
        ),
        (
            "Haus/Internetvertrag",
            "Läuft bis 2027-02, Kündigung 3 Monate vorher.\n",
        ),
        ("Haus/WLAN", "Netzwerk ncrs-home, Passwort am Router.\n"),
        ("Arbeit/Fahrplan", "# Fahrplan\n\n- Notizen-Tab\n- Git-Ansicht\n"),
        (
            "Arbeit/Besprechung 2026-10-12",
            "Tagesordnung: Release, Store-Bilder.\n",
        ),
        ("Arbeit/Ideen", "- etwas Kleines\n"),
        (
            "Arbeit/Fragen fürs Gespräch",
            "1. Warum dieses Team?\n2. Was hast du gebaut?\n",
        ),
        ("Arbeit/Spesen", "Bahn 48 EUR, Hotel 210 EUR.\n"),
        ("Reisen/Italien im Mai", "Heizung im Hotel prüfen.\n"),
        (
            "Reisen/Packliste",
            "- Reisepass\n- Ladegerät\n- Regenschirm\n",
        ),
        (
            "Reisen/Zugtickets",
            "Gebucht, das PDF liegt in Downloads.\n",
        ),
        (
            "Reisen/Lissabon",
            "Tram 28, Pastel de Nata, die Aussichtspunkte.\n",
        ),
        ("Bücher", "- Die Enteigneten\n- Piranesi\n"),
        ("Geschenkideen", "Keramiktasse für Anna.\n"),
        (
            "Rezepte",
            "Pasta e ceci: Kichererbsen, Rosmarin, Tomate.\n",
        ),
    ],
    offer: "---\nfile: /Users/alex/Documents/Haus/Angebot-Vaillant.pdf\n---\nAngebot gültig bis 31. Dezember, Heizung inklusive Einbau 14.800 EUR.\n",
};

pub fn notes_text(language: Language) -> &'static NotesText {
    match language {
        Language::German => &NOTES_DE,
        _ => &NOTES_EN,
    }
}

/// Folder below the target, sender and kind the rule files under it.
pub type FilingFolder = (&'static str, &'static str, &'static str);

const FILING_EN: [FilingFolder; 8] = [
    ("Invoices/Skyline Telecom", "Skyline Telecom", "Invoice"),
    ("Invoices/Northwind Energy", "Northwind Energy", "Invoice"),
    ("Contracts", "Skyline Mobile", "Contract"),
    ("Insurance", "Allianz", "Policy"),
    ("Tax/2025", "Revenue Office", "Tax notice"),
    ("Tax/2026", "Revenue Office", "Prepayment"),
    ("Salary", "Initech Ltd", "Payslip"),
    ("Warranty", "Electro Mart", "Receipt"),
];

const FILING_DE: [FilingFolder; 8] = [
    ("Rechnungen/Telekom", "Telekom", "Rechnung"),
    (
        "Rechnungen/Stadtwerke Leipzig",
        "Stadtwerke Leipzig",
        "Rechnung",
    ),
    ("Verträge", "Vodafone", "Vertrag"),
    ("Versicherung", "Allianz", "Police"),
    ("Steuer/2025", "Finanzamt Leipzig", "Steuerbescheid"),
    ("Steuer/2026", "Finanzamt Leipzig", "Vorauszahlung"),
    ("Gehalt", "Initech GmbH", "Gehaltsabrechnung"),
    ("Garantie", "Elektro Markt", "Kaufbeleg"),
];

pub fn filing_folders(language: Language) -> &'static [FilingFolder; 8] {
    match language {
        Language::German => &FILING_DE,
        _ => &FILING_EN,
    }
}

pub fn filing_target_name(language: Language) -> &'static str {
    match language {
        Language::German => "Dokumente",
        _ => "Documents",
    }
}

/// The `number`th file already in folder `at` of the target, so the plan shows "schon da" and
/// siblings of the new files.
pub fn filing_existing_name(language: Language, at: usize, number: usize) -> String {
    let (_, sender, kind) = filing_folders(language)[at];
    format!(
        "2025-{:02}-{:02} {sender} {kind}.pdf",
        6 + number,
        3 + 5 * number
    )
}

/// Rows 3, 6 and 9 of ten are "schon da", "keine Regel passt" and "kein Text erkannt".
fn is_undecided(index: usize) -> bool {
    matches!(index % 10, 6 | 9)
}

/// Whether the file's own name says what it is, so it keeps its name and only goes where it
/// belongs: invoices under Rechnungen, notices under Steuer.
fn names_itself(index: usize, at: usize) -> bool {
    !is_undecided(index) && matches!(at, 0 | 1 | 4 | 5)
}

/// What a scanner or a phone leaves in the source folder, one name per index. A name that says
/// what the file is only appears where the plan files it accordingly.
pub fn filing_source_name(language: Language, index: usize) -> String {
    let german = language == Language::German;
    let at = index % 8;
    if names_itself(index, at) {
        return match (at < 2, german) {
            (true, true) => format!("Rechnung_{}.pdf", 88_400 + index),
            (true, false) => format!("Invoice_{}.pdf", 88_400 + index),
            (false, true) => format!("Bescheid_{}.pdf", 2_000 + index),
            (false, false) => format!("Notice_{}.pdf", 2_000 + index),
        };
    }
    match index % 4 {
        0 => format!("Scan_{:04}.pdf", 40 + index),
        1 => format!("IMG_{}.jpg", 4_700 + index),
        2 => format!("SKM_C{}.pdf", 25_000 + index * 13),
        _ if german => format!("Dokument ({index}).pdf"),
        _ => format!("Document ({index}).pdf"),
    }
}

/// The name in the target: the date read from the text, then the file's own name where it says
/// what it is, else sender and kind.
pub fn filing_target_file(language: Language, index: usize, at: usize) -> String {
    let (_, sender, kind) = filing_folders(language)[at];
    let date = format!("2026-{:02}-{:02}", index % 12 + 1, index * 3 % 28 + 1);
    if names_itself(index, at) && (index / 8) % 2 == 0 {
        let source = filing_source_name(language, index);
        let stem = source
            .rsplit_once('.')
            .map_or(source.as_str(), |(stem, _)| stem);
        format!("{date} {stem}.pdf")
    } else {
        format!("{date} {sender} {kind}.pdf")
    }
}

/// Sample file names of the Downloads panel in German; the English ones are the base.
const GERMAN_NAMES: [(&str, &str); 26] = [
    ("Installers", "Installationsdateien"),
    ("Invoices", "Rechnungen"),
    ("Screenshots", "Bildschirmfotos"),
    ("Taxes 2025", "Steuer 2025"),
    ("Trips", "Reisen"),
    ("Wallpapers", "Hintergrundbilder"),
    ("bank-statement", "kontoauszug"),
    ("boarding-pass", "bordkarte"),
    ("budget", "haushalt"),
    ("contract-signed", "vertrag-unterschrieben"),
    ("holiday", "urlaub"),
    ("invoice", "rechnung"),
    ("lease-agreement", "mietvertrag"),
    ("manual", "anleitung"),
    ("meeting-notes", "besprechungsnotizen"),
    ("podcast-ep", "podcast-folge"),
    ("backup-", "sicherung-"),
    ("receipts", "belege"),
    ("project", "projekt"),
    ("receipt-apple", "quittung-apple"),
    ("resume-alex", "lebenslauf-alex"),
    ("screenshot-", "bildschirmfoto-"),
    ("slides-q3", "folien-q3"),
    ("tax-return", "steuererklaerung"),
    ("ticket-concert", "ticket-konzert"),
    ("wallpaper-4k", "hintergrund-4k"),
];

pub fn german_name(name: &str) -> String {
    GERMAN_NAMES
        .iter()
        .fold(name.to_owned(), |text, (english, german)| {
            text.replace(english, german)
        })
}

/// Names of the document search: the file, the sender, the kind and the tags in German.
pub fn german_document(
    name: &str,
    sender: &'static str,
    kind: &'static str,
    tags: &[&'static str],
) -> (String, &'static str, &'static str, Vec<&'static str>) {
    let sender = match sender {
        "Stadtwerke" => "Stadtwerke Leipzig",
        other => other,
    };
    let kind = match kind {
        "payslip" => "Gehaltsabrechnung",
        other => other,
    };
    let tags = tags
        .iter()
        .map(|tag| match *tag {
            "paid" => "Bezahlt",
            "tax" => "Steuer",
            other => other,
        })
        .collect();
    let name = name
        .replace("payslip", "gehaltsabrechnung")
        .replace("tax-notice", "steuerbescheid");
    (name, sender, kind, tags)
}
