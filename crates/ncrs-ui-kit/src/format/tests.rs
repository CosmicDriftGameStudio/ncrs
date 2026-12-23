use super::*;

#[test]
fn download_figures_round_to_megabytes_and_clamp_the_percentage() {
    let figures = |received, total| download_figures(received, total);
    assert_eq!(
        figures(312_400_000, 639_000_000),
        ("312".to_owned(), "639".to_owned(), "49".to_owned())
    );
    assert_eq!(figures(0, 0).2, "0");
    assert_eq!(figures(900, 600).2, "100");
}

#[test]
fn counts_are_grouped_by_thousands() {
    assert_eq!(grouped(0, Language::English), "0");
    assert_eq!(grouped(999, Language::English), "999");
    assert_eq!(grouped(2421, Language::English), "2,421");
    assert_eq!(grouped(12345, Language::English), "12,345");
    assert_eq!(grouped(1_234_567, Language::English), "1,234,567");
}

#[test]
fn a_cut_path_keeps_its_folder_and_loses_the_middle_of_the_file_name() {
    let what = "Rechnungen/2026/2026-11-27 Stadtwerke Nord Abschlag Dezember.pdf";
    let cut = ellipsize_keeping_folder(what, 40);
    assert!(cut.starts_with("Rechnungen/2026/"));
    assert!(cut.ends_with(".pdf"));
    assert!(cut.contains(ELLIPSIS));
    assert!(cut.chars().count() <= 40);
    assert_eq!(ellipsize_keeping_folder("a/b.pdf", 40), "a/b.pdf");
    let shown = fit_keeping_folder(what, 300.0, 14.0);
    assert!(shown.starts_with("Rechnungen/2026/") && shown.ends_with(".pdf"));
}

#[test]
fn amounts_group_thousands_and_write_the_euro_sign_in_german() {
    let amount = |minor_units, code: &str| Amount {
        minor_units,
        currency: ncrs_index_types::Currency::new(code).unwrap(),
    };
    assert_eq!(
        amount_shown(&amount(142_400, "EUR"), Language::German),
        "1.424,00 €"
    );
    assert_eq!(
        amount_shown(&amount(12_200, "EUR"), Language::German),
        "122,00 €"
    );
    assert_eq!(
        amount_shown(&amount(-705, "USD"), Language::German),
        "-7,05 USD"
    );
    assert_eq!(
        amount_shown(&amount(142_400, "EUR"), Language::English),
        "1,424.00 EUR"
    );
}

#[test]
fn formats_sizes() {
    assert_eq!(size(0), "0 B");
    assert_eq!(size(999), "999 B");
    assert_eq!(size(1500), "1.5 KB");
    assert_eq!(size(5_000_000), "5.0 MB");
}

#[test]
fn shown_names_make_direction_and_control_characters_visible() {
    assert_eq!(shown_name("plain.pdf"), "plain.pdf");
    assert_eq!(shown_name("a\u{202E}fdp.exe"), "a<U+202E>fdp.exe");
    assert_eq!(shown_name("Finder\u{2060}"), "Finder<U+2060>");
    assert_eq!(shown_name("a\nb"), "a\u{240A}b");
    for glyph in [
        '\u{034F}', '\u{115F}', '\u{1160}', '\u{2028}', '\u{2029}', '\u{206A}', '\u{206F}',
        '\u{3164}', '\u{FFF9}', '\u{FFFB}',
    ] {
        let code = u32::from(glyph);
        assert_eq!(shown_name(&glyph.to_string()), format!("<U+{code:04X}>"));
    }
}

#[test]
fn a_size_just_below_a_unit_moves_up_and_german_gets_a_comma() {
    assert_eq!(size(999_999), "1.0 MB");
    assert_eq!(size(999_999_999), "1.0 GB");
    assert_eq!(size_shown(1500, Language::German), "1,5 KB");
    assert_eq!(size_shown(1500, Language::English), "1.5 KB");
}

const LONG_PATH: &str = "/home/user/documents/company-a/2024/invoices/invoice-0042.pdf";

#[test]
fn short_text_is_left_alone() {
    assert_eq!(ellipsize_end("invoice.pdf", 11), "invoice.pdf");
    assert_eq!(ellipsize_middle("/a/invoice.pdf", 40), "/a/invoice.pdf");
    assert_eq!(ellipsize_end("", 0), "");
    assert_eq!(ellipsize_middle("", 0), "");
}

#[test]
fn the_end_cut_fits_the_budget_and_marks_the_cut() {
    let cut = ellipsize_end(&"x".repeat(200), 20);
    assert_eq!(cut.chars().count(), 20);
    assert!(cut.ends_with('…'));
}

#[test]
fn the_middle_cut_keeps_the_last_path_component() {
    for max_chars in [20, 25, 30, 40] {
        let cut = ellipsize_middle(LONG_PATH, max_chars);
        assert!(cut.chars().count() <= max_chars, "{cut}");
        assert!(cut.ends_with("/invoice-0042.pdf"), "{cut}");
        assert!(cut.starts_with('/') && cut.contains('…'), "{cut}");
    }
}

#[test]
fn a_budget_smaller_than_the_file_name_keeps_the_end_of_it() {
    let cut = ellipsize_middle(LONG_PATH, 8);
    assert_eq!(cut.chars().count(), 8);
    assert!(cut.starts_with('…') && cut.ends_with("42.pdf"), "{cut}");
}

#[test]
fn non_ascii_text_is_cut_on_characters() {
    let umlauts = "/Büro/Müller & Söhne/Übersicht-Größe-ÄÖÜ-äöüß-€€€.pdf";
    for max_chars in [0, 1, 2, 5, 12, 30] {
        assert!(ellipsize_end(umlauts, max_chars).chars().count() <= max_chars);
        assert!(ellipsize_middle(umlauts, max_chars).chars().count() <= max_chars);
    }
    let cut = ellipsize_middle(umlauts, 30);
    assert!(cut.ends_with("€€€.pdf"), "{cut}");
    assert_eq!(ellipsize_end("日本語のファイル名", 4), "日本語…");
}

const BODY: f32 = 12.0;

#[test]
fn narrow_glyphs_take_as_much_room_as_any_glyph_of_the_monospace_font() {
    assert_eq!(estimated_width("illi", BODY), estimated_width("abcd", BODY));
    assert_eq!(estimated_width("abcd", BODY), estimated_width("ABCD", BODY));
    assert_eq!(estimated_width("1234", BODY), estimated_width("abcd", BODY));
    assert!(estimated_width("mmmm", BODY) > estimated_width("ABCD", BODY));
    assert!(estimated_width("日本", BODY) > estimated_width("ÄÖ", BODY));
    assert_eq!(estimated_width("", BODY), 0.0);
}

#[test]
fn the_end_cut_never_exceeds_the_width_and_marks_the_cut() {
    let name = "197812 – Rechnung 2025-0012 Stadtwerke Musterstadt GmbH.pdf";
    for width in [0.0, 5.0, 40.0, 120.0, 200.0, 300.0] {
        let cut = fit_end(name, width, BODY);
        assert!(estimated_width(&cut, BODY) <= width, "{width}: {cut}");
    }
    let cut = fit_end(name, 120.0, BODY);
    assert!(cut.ends_with('…') && cut.starts_with("197812"), "{cut}");
    assert_eq!(fit_end("short.pdf", 200.0, BODY), "short.pdf");
}

#[test]
fn the_middle_cut_keeps_the_extension_of_a_name() {
    let name = "22dd1abd-d1f8-45fe-aae7-5c0ffee12345.pdf";
    for width in [90.0, 120.0, 160.0, 200.0] {
        let cut = fit_middle(name, width, BODY);
        assert!(estimated_width(&cut, BODY) <= width, "{width}: {cut}");
        assert!(cut.ends_with(".pdf") && cut.contains('…'), "{cut}");
        assert!(cut.starts_with("22dd"), "{cut}");
    }
    assert_eq!(fit_middle("a.pdf", 200.0, BODY), "a.pdf");
}

#[test]
fn the_middle_cut_keeps_the_last_component_of_a_path() {
    let cut = fit_middle(LONG_PATH, 260.0, BODY);
    assert!(estimated_width(&cut, BODY) <= 260.0, "{cut}");
    assert!(
        cut.ends_with("/invoice-0042.pdf") && cut.starts_with('/'),
        "{cut}"
    );
    assert_eq!(fit_middle(LONG_PATH, 3.0, BODY), "");
}

fn plain_file(name: &str) -> FileEntry {
    FileEntry {
        name: name.into(),
        path: name.into(),
        is_dir: false,
        is_symlink: false,
        is_parent: false,
        size: 0,
        modified: None,
        folder_size: None,
        details: Default::default(),
    }
}

#[test]
fn sizes_follow_the_size_setting() {
    assert_eq!(
        size_in(1_234_567, SizeFormat::Bytes, Language::English),
        "1,234,567 B"
    );
    assert_eq!(
        size_in(1_234_567, SizeFormat::Kilobytes, Language::English),
        "1,235 KB"
    );
    assert_eq!(
        size_in(1_234_567, SizeFormat::Readable, Language::English),
        "1.2 MB"
    );
    assert_eq!(size_in(0, SizeFormat::Kilobytes, Language::English), "0 KB");
    assert_eq!(
        size_in(10, SizeFormat::Kilobytes, Language::English),
        "1 KB"
    );
    assert_eq!(
        size_in(u64::MAX, SizeFormat::Kilobytes, Language::English)
            .chars()
            .last(),
        Some('B')
    );
}

#[test]
fn permissions_show_type_bits_and_the_special_bits() {
    assert_eq!(permission_string(0o755, 'd'), "drwxr-xr-x");
    assert_eq!(permission_string(0o644, '-'), "-rw-r--r--");
    assert_eq!(permission_string(0o777, 'l'), "lrwxrwxrwx");
    assert_eq!(permission_string(0o4755, '-'), "-rwsr-xr-x");
    assert_eq!(permission_string(0o4644, '-'), "-rwSr--r--");
    assert_eq!(permission_string(0o2755, 'd'), "drwxr-sr-x");
    assert_eq!(permission_string(0o1777, 'd'), "drwxrwxrwt");
    assert_eq!(permission_string(0o1776, 'd'), "drwxrwxrwT");

    let mut entry = plain_file("a");
    assert_eq!(permissions(&entry), "");
    entry.details.mode = Some(0o640);
    assert_eq!(permissions(&entry), "-rw-r-----");
    entry.is_symlink = true;
    assert!(permissions(&entry).starts_with('l'));
}

#[test]
fn windows_attributes_are_three_letters() {
    let mut entry = plain_file("a");
    let attributes = |read_only, hidden, system| {
        Some(WindowsAttributes {
            read_only,
            hidden,
            system,
        })
    };
    entry.details.windows = attributes(true, false, false);
    assert_eq!(permissions(&entry), "R--");
    entry.details.windows = attributes(false, true, false);
    assert_eq!(permissions(&entry), "-H-");
    entry.details.windows = attributes(false, false, true);
    assert_eq!(permissions(&entry), "--S");
}

#[test]
fn the_extension_is_empty_for_folders_and_names_without_a_dot() {
    assert_eq!(extension(&plain_file("report.final.PDF")), "PDF");
    assert_eq!(extension(&plain_file("Makefile")), "");
    assert_eq!(extension(&plain_file(".bashrc")), "");
    let mut folder = plain_file("archive.d");
    folder.is_dir = true;
    assert_eq!(extension(&folder), "");
}

fn local(year: i32, month: u32, day: u32, hour: u32, minute: u32) -> DateTime<Local> {
    use chrono::TimeZone as _;
    Local
        .with_ymd_and_hms(year, month, day, hour, minute, 0)
        .single()
        .unwrap()
}

#[test]
fn dates_are_written_in_the_chosen_format() {
    let now = local(2026, 11, 7, 15, 0);
    let written = |at, format| date_text(at, now, format, Language::English);

    assert_eq!(
        written(local(2026, 11, 7, 14, 3), DateFormat::Iso),
        "2026-11-07 14:03"
    );
    assert_eq!(
        written(local(2026, 11, 5, 16, 12), DateFormat::Short),
        "Nov 5 16:12"
    );
    assert_eq!(
        written(local(2025, 11, 5, 16, 12), DateFormat::Short),
        "Nov 5 2025"
    );
    assert_eq!(
        date_text(
            local(2026, 11, 5, 16, 12),
            now,
            DateFormat::Short,
            Language::German
        ),
        "05.11. 16:12"
    );
}

#[test]
fn relative_dates_step_from_minutes_to_hours_to_yesterday_to_the_short_date() {
    let now = local(2026, 11, 7, 15, 0);
    let relative = |at| date_text(at, now, DateFormat::Relative, Language::English);

    assert_eq!(relative(local(2026, 11, 7, 14, 55)), "5 min ago");
    assert_eq!(relative(local(2026, 11, 7, 15, 0)), "1 min ago");
    assert_eq!(relative(local(2026, 11, 7, 12, 0)), "3 h ago");
    assert_eq!(relative(local(2026, 11, 6, 9, 30)), "yesterday 09:30");
    assert_eq!(relative(local(2026, 11, 5, 9, 30)), "Nov 5 09:30");
    assert_eq!(relative(local(2026, 11, 8, 9, 30)), "Nov 8 09:30");
}

#[test]
fn a_computed_folder_shows_its_size_and_marks_a_partial_one() {
    let folder = |folder_size| FileEntry {
        name: "d".into(),
        path: "d".into(),
        is_dir: true,
        is_symlink: false,
        is_parent: false,
        size: 0,
        modified: None,
        folder_size,
        details: Default::default(),
    };
    let computed = |bytes, partial| Some(ncrs_core::FolderSize { bytes, partial });

    assert_eq!(entry_size(&folder(None)), Msg::MarkerDir.text());
    assert_eq!(entry_size(&folder(computed(1500, false))), "1.5 KB");
    assert_eq!(entry_size(&folder(computed(1500, true))), "1.5 KB+");
}

#[test]
fn a_name_too_wide_for_the_room_is_cut_in_its_middle_without_the_folder() {
    let path = "/Documents/Vaillant/Vaillant-offer-heat-pump-part-0.pdf";
    let cut = fit_path_or_name_middle(path, 150.0, BODY);
    assert!(estimated_width(&cut, BODY) <= 150.0, "{cut}");
    assert!(
        cut.starts_with("Vaillant") && cut.contains('…') && cut.ends_with("0.pdf"),
        "{cut}"
    );
}

#[test]
fn a_name_that_fits_keeps_the_cut_of_the_path() {
    assert_eq!(
        fit_path_or_name_middle(LONG_PATH, 260.0, BODY),
        fit_middle(LONG_PATH, 260.0, BODY)
    );
    assert_eq!(fit_path_or_name_middle("/a.pdf", 200.0, BODY), "/a.pdf");
}
