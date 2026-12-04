use super::*;

const LANG: Language = Language::English;

fn target(name: &str, is_dir: bool, mode: u32) -> PermissionTarget {
    PermissionTarget {
        path: format!("/home/anna/{name}").into(),
        is_dir,
        mode: Some(mode),
        owner: Some("anna".into()),
        group: Some("staff".into()),
        read_only: None,
        owned_by_me: true,
    }
}

fn dialog_of(targets: Vec<PermissionTarget>) -> PermissionsDialog {
    PermissionsDialog::new(targets, false)
}

fn one(mode: u32) -> PermissionsDialog {
    dialog_of(vec![target("a.txt", false, mode)])
}

#[test]
fn the_boxes_show_the_mode_and_nothing_is_touched() {
    let dialog = one(0o644);
    assert_eq!(dialog.state(0), Check::On);
    assert_eq!(dialog.state(2), Check::Off);
    assert_eq!(dialog.state(6), Check::On);
    assert_eq!(dialog.octal_text(), "644");
    assert_eq!(dialog.symbolic().as_deref(), Some("rw-r--r--"));
    assert_eq!(dialog.plan(), None);
}

#[test]
fn a_bit_that_differs_between_entries_is_mixed() {
    let dialog = dialog_of(vec![target("a", false, 0o644), target("b", false, 0o664)]);
    assert_eq!(dialog.state(4), Check::Mixed);
    assert_eq!(dialog.state(0), Check::On);
    assert_eq!(dialog.octal_text(), "");
    assert_eq!(dialog.symbolic(), None);
}

#[test]
fn a_plain_box_toggles_and_a_mixed_box_goes_round() {
    let mut dialog = dialog_of(vec![target("a", false, 0o644), target("b", false, 0o664)]);
    dialog.click(4);
    assert_eq!(dialog.state(4), Check::On);
    dialog.click(4);
    assert_eq!(dialog.state(4), Check::Off);
    dialog.click(4);
    assert_eq!(dialog.state(4), Check::Mixed);
    assert_eq!(dialog.plan(), None, "back on mixed it is untouched");

    dialog.click(2);
    assert_eq!(dialog.state(2), Check::On);
    dialog.click(2);
    assert_eq!(dialog.state(2), Check::Off);
}

#[test]
fn the_plan_sets_and_clears_only_touched_bits() {
    let mut dialog = one(0o644);
    dialog.click(2);
    dialog.click(1);
    let plan = dialog.plan().unwrap();
    assert_eq!(plan.edit.set, 0o100);
    assert_eq!(plan.edit.clear, 0o200);
    assert_eq!(plan.edit.read_only, None);
    assert_eq!(plan.recurse, None);
}

#[test]
fn the_octal_field_follows_the_boxes_and_the_boxes_follow_the_field() {
    let mut dialog = one(0o644);
    dialog.click(2);
    assert_eq!(dialog.octal_text(), "744");

    dialog.type_octal("600".into());
    assert_eq!(dialog.state(0), Check::On);
    assert_eq!(dialog.state(1), Check::On);
    assert_eq!(dialog.state(3), Check::Off);
    assert_eq!(dialog.octal_text(), "600");
    let plan = dialog.plan().unwrap();
    assert_eq!(plan.edit.set, 0o600);
    assert_eq!(plan.edit.clear, 0o7777 & !0o600);
}

#[test]
fn an_invalid_number_stays_in_the_field_only() {
    let mut dialog = one(0o644);
    dialog.type_octal("89".into());
    assert_eq!(dialog.octal_text(), "89");
    assert_eq!(dialog.state(0), Check::On);
    assert_eq!(dialog.plan(), None);
    dialog.type_octal("12".into());
    dialog.type_octal("7777x".into());
    assert_eq!(dialog.plan(), None);
}

#[test]
fn a_special_bit_opens_the_advanced_part_and_makes_four_digits() {
    assert!(!one(0o755).advanced_open());
    let dialog = one(0o4755);
    assert!(dialog.advanced_open());
    assert_eq!(dialog.octal_text(), "4755");
    assert_eq!(dialog.symbolic().as_deref(), Some("rwsr-xr-x"));

    let mut typed = one(0o644);
    typed.type_octal("1777".into());
    assert!(typed.advanced_open());
    assert_eq!(typed.symbolic().as_deref(), Some("rwxrwxrwt"));
}

#[test]
fn the_contents_only_count_with_a_folder_and_the_switch() {
    let mut files = one(0o644);
    files.toggle_contents();
    assert!(!files.has_folder());
    assert_eq!(files.plan(), None);

    let mut folder = dialog_of(vec![target("d", true, 0o755)]);
    assert_eq!(folder.plan(), None);
    folder.toggle_contents();
    folder.set_for_files(ForFiles::WithoutExecute);
    folder.set_for_folders(ForFolders::Unchanged);
    let plan = folder.plan().unwrap();
    assert_eq!(
        plan.recurse,
        Some((ForFiles::WithoutExecute, ForFolders::Unchanged))
    );
}

#[test]
fn owner_and_group_are_hints_under_the_rows() {
    let same = one(0o644);
    assert_eq!(same.owner_hint(LANG), "anna · you");
    assert_eq!(same.group_hint(LANG), "staff");

    let mut other = target("b", false, 0o644);
    other.owner = Some("bob".into());
    other.owned_by_me = false;
    let mixed = dialog_of(vec![target("a", false, 0o644), other]);
    assert_eq!(mixed.owner_hint(LANG), "mixed");

    let mut stranger = target("c", false, 0o644);
    stranger.owned_by_me = false;
    assert_eq!(dialog_of(vec![stranger]).owner_hint(LANG), "anna");
}

#[test]
fn the_title_names_one_entry_or_counts_several() {
    assert_eq!(one(0o644).title(LANG), "Permissions – a.txt");
    let several = dialog_of(vec![
        target("a", false, 0o644),
        target("b", false, 0o644),
        target("d", true, 0o755),
    ]);
    assert_eq!(several.title(LANG), "Permissions – 2 files, 1 folder");
    let files = dialog_of(vec![target("a", false, 0o644), target("b", false, 0o644)]);
    assert_eq!(files.title(LANG), "Permissions – 2 files");
    let folders = dialog_of(vec![
        target("d", true, 0o755),
        target("e", true, 0o755),
        target("f", true, 0o755),
    ]);
    assert_eq!(folders.title(LANG), "Permissions – 3 folders");
    let one_each = dialog_of(vec![target("a", false, 0o644), target("d", true, 0o755)]);
    assert_eq!(one_each.title(LANG), "Permissions – 1 file, 1 folder");
}

#[test]
fn on_windows_only_read_only_goes_into_the_plan() {
    let mut read_only = target("a", false, 0);
    read_only.mode = None;
    read_only.read_only = Some(false);
    let mut dialog = PermissionsDialog::new(vec![read_only], true);
    assert_eq!(dialog.state(READ_ONLY), Check::Off);
    assert_eq!(dialog.plan(), None);
    dialog.click(READ_ONLY);
    let plan = dialog.plan().unwrap();
    assert_eq!(plan.edit.read_only, Some(true));
    assert_eq!((plan.edit.set, plan.edit.clear), (0, 0));
}

#[test]
fn the_parent_row_is_never_a_target() {
    let parent = FileEntry {
        name: "..".into(),
        path: "/home".into(),
        is_dir: true,
        is_symlink: false,
        is_parent: true,
        size: 0,
        modified: None,
        folder_size: None,
        details: Default::default(),
    };
    assert!(targets_of(&[parent]).is_empty());
}

#[test]
fn a_number_made_invalid_again_applies_nothing() {
    let mut dialog = one(0o600);
    dialog.type_octal("644".into());
    assert!(dialog.plan().is_some());
    dialog.type_octal("64".into());
    assert!(!dialog.octal_is_valid());
    assert_eq!(dialog.plan(), None);
}

#[test]
fn files_and_folders_have_their_own_presets_and_a_mix_has_none() {
    let numbers = |dialog: &PermissionsDialog| -> Vec<u32> {
        dialog.presets().iter().map(|(_, mode)| *mode).collect()
    };
    assert_eq!(numbers(&one(0o644)), [0o600, 0o644, 0o755]);
    let folder = dialog_of(vec![target("d", true, 0o755)]);
    assert_eq!(numbers(&folder), [0o700, 0o755, 0o775]);
    let mix = dialog_of(vec![target("d", true, 0o755), target("f", false, 0o644)]);
    assert!(mix.presets().is_empty());
}

#[test]
fn a_preset_sets_every_box_like_a_typed_number() {
    let mut dialog = dialog_of(vec![target("a", false, 0o644), target("b", false, 0o664)]);
    dialog.apply_preset(0o600);
    assert_eq!(dialog.octal_text(), "600");
    assert!(!dialog.has_mixed_box());
    let plan = dialog.plan().unwrap();
    assert_eq!(plan.edit.set, 0o600);
    assert_eq!(plan.edit.clear, 0o7177);
}

#[test]
fn the_summary_of_one_file_names_the_right_and_before_and_after() {
    let mut dialog = one(0o644);
    assert_eq!(dialog.summary(LANG).unwrap().head, "Nothing changes yet");
    dialog.click(6);
    let summary = dialog.summary(LANG).unwrap();
    assert_eq!(
        summary.head,
        "Changes 1 right on 1 file: Others can no longer read"
    );
    assert_eq!(
        summary.lines[0],
        "before rw-r--r-- (644) · after rw-r----- (640)"
    );
    assert!(!summary.irreversible);
}

#[test]
fn the_summary_of_several_files_counts_only_the_ones_that_change() {
    let mut dialog = dialog_of(vec![
        target("a", false, 0o644),
        target("b", false, 0o640),
        target("c", false, 0o644),
    ]);
    assert!(dialog.has_mixed_box());
    dialog.click(6);
    let summary = dialog.summary(LANG).unwrap();
    assert_eq!(
        summary.head,
        "Changes 1 right on 1 of 3 files · runs in the background"
    );
    assert_eq!(summary.lines[0], "Others · Read: now on for all 3");
    assert_eq!(
        summary.lines[1],
        "new only for b, the other 2 had it already"
    );
}

#[test]
fn a_right_that_is_already_there_changes_nothing() {
    let mut dialog = one(0o644);
    dialog.click(6);
    dialog.click(6);
    let summary = dialog.summary(LANG).unwrap();
    assert_eq!(
        summary.head,
        "Nothing to change: the entries already have these rights"
    );
}

#[test]
fn the_count_belongs_to_the_state_it_was_started_for() {
    let mut dialog = dialog_of(vec![target("d", true, 0o755)]);
    assert!(
        dialog.begin_count().is_none(),
        "nothing goes into the folder yet"
    );
    dialog.toggle_contents();
    assert!(dialog.is_recursive());

    let first = dialog.begin_count().unwrap();
    assert_eq!(dialog.counting(), &Counting::Running);
    dialog.click(6);
    let second = dialog.begin_count().unwrap();
    assert!(
        first.stopped.load(Ordering::Relaxed),
        "the first count is told to stop"
    );
    assert!(!second.stopped.load(Ordering::Relaxed));

    let counted = WorkCount {
        entries: 5,
        already_fitting: 2,
        foreign: 1,
        below_folders: 1,
        below_files: 3,
        ..WorkCount::default()
    };
    dialog.finish_count(first.generation, Some(counted.clone()));
    assert_eq!(
        dialog.counting(),
        &Counting::Running,
        "an old count is dropped"
    );
    dialog.finish_count(second.generation, Some(counted));
    assert_eq!(dialog.apply_label(LANG), "Change 2");
    assert!(dialog
        .contents_line(LANG)
        .starts_with("4 entries inside: 1 folders, 3 files"));
    let summary = dialog.summary(LANG).unwrap();
    assert_eq!(
        summary.head,
        "Changes 2 of 5 entries · 2 already match · runs in the background"
    );
    assert!(summary.irreversible);
    assert_eq!(
        summary.foreign.as_deref(),
        Some("1 belongs to other users: you may not change it, it is skipped.")
    );
}

#[test]
fn the_button_has_no_number_while_counting() {
    let mut dialog = dialog_of(vec![target("d", true, 0o755)]);
    assert_eq!(dialog.apply_label(LANG), "Apply");
    dialog.toggle_contents();
    dialog.click(6);
    drop(dialog.begin_count());
    assert_eq!(dialog.apply_label(LANG), "Change");
    assert!(dialog
        .summary(LANG)
        .unwrap()
        .head
        .contains("number follows"));
}

#[test]
fn turning_execute_off_warns_for_the_folders_inside() {
    let mut dialog = dialog_of(vec![target("d", true, 0o755)]);
    dialog.toggle_contents();
    assert!(!dialog.folders_effect(LANG).1);
    dialog.click(2);
    assert!(dialog.folders_effect(LANG).1);
    dialog.set_for_folders(ForFolders::Unchanged);
    assert!(!dialog.folders_effect(LANG).1);
}

#[test]
fn files_are_told_when_the_boxes_make_them_startable() {
    let mut dialog = dialog_of(vec![target("d", true, 0o755)]);
    dialog.toggle_contents();
    dialog.click(0);
    assert!(dialog.files_effect(LANG).contains("including Execute"));
    dialog.set_for_files(ForFiles::WithoutExecute);
    assert!(dialog.files_effect(LANG).contains("none can be started"));
}
