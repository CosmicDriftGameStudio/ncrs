//! Which folders the catalog lists on each system.
#![allow(
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::panic,
    clippy::tests_outside_test_module,
    reason = "test code: a failing assertion is the signal; an integration test file: the tests are the file"
)]

mod common;

use std::ffi::OsString;
use std::path::{Path, PathBuf};
use std::time::{Duration, SystemTime};

use common::write;
use ncrs_space::{catalog, CatalogId, Os, Place, SpaceSettings};
use tempfile::TempDir;

fn no_env(_: &str) -> Option<OsString> {
    None
}

fn ids(places: &[Place]) -> Vec<CatalogId> {
    places.iter().map(|place| place.id).collect()
}

fn project(root: &Path, name: &str, with_manifest: bool) -> PathBuf {
    let folder = root.join(name);
    write(&folder.join("target/debug/out"), 10);
    if with_manifest {
        write(&folder.join("Cargo.toml"), 1);
    }
    folder
}

#[test]
fn a_target_folder_is_found_only_beside_a_cargo_toml() {
    let home = TempDir::new().unwrap();
    let rust = project(home.path(), "rust-app", true);
    let other = project(home.path(), "not-rust", false);

    let places = catalog(
        Os::Linux,
        home.path(),
        &no_env,
        &[rust.clone(), other],
        &SpaceSettings::default(),
    );

    assert_eq!(ids(&places), [CatalogId::CargoTarget]);
    assert_eq!(places[0].path, rust.join("target"));
    assert!(places[0].tools.contains(&"cargo"));
}

#[test]
fn only_what_exists_is_listed_and_a_symlink_is_not() {
    let home = TempDir::new().unwrap();
    assert!(catalog(
        Os::Linux,
        home.path(),
        &no_env,
        &[],
        &SpaceSettings::default()
    )
    .is_empty());

    write(&home.path().join(".bun/install/cache/a"), 5);
    let places = catalog(
        Os::Linux,
        home.path(),
        &no_env,
        &[],
        &SpaceSettings::default(),
    );
    assert_eq!(ids(&places), [CatalogId::Bun]);

    #[cfg(unix)]
    {
        let elsewhere = TempDir::new().unwrap();
        std::fs::create_dir_all(home.path().join(".gradle")).unwrap();
        std::os::unix::fs::symlink(elsewhere.path(), home.path().join(".gradle/caches")).unwrap();
        let through_symlink = catalog(
            Os::Linux,
            home.path(),
            &no_env,
            &[],
            &SpaceSettings::default(),
        );
        assert_eq!(ids(&through_symlink), [CatalogId::Bun]);
    }
}

#[test]
fn a_worktree_of_a_listed_repo_gets_its_target_too() {
    let home = TempDir::new().unwrap();
    let repo = project(home.path(), "repo", true);
    let linked = project(home.path(), "linked", true);
    let admin = repo.join(".git/worktrees/linked");
    std::fs::create_dir_all(&admin).unwrap();
    std::fs::write(
        admin.join("gitdir"),
        format!("{}\n", linked.join(".git").display()),
    )
    .unwrap();

    let places = catalog(
        Os::Linux,
        home.path(),
        &no_env,
        std::slice::from_ref(&repo),
        &SpaceSettings::default(),
    );

    let paths: Vec<_> = places.iter().map(|place| place.path.clone()).collect();
    assert_eq!(paths, [repo.join("target"), linked.join("target")]);
}

#[test]
fn a_catalog_off_name_is_matched_ignoring_case() {
    let home = TempDir::new().unwrap();
    write(&home.path().join(".npm/_cacache/a"), 5);
    let settings = SpaceSettings {
        catalog_off: vec!["Npm".to_owned()],
        ..SpaceSettings::default()
    };

    assert!(catalog(Os::Linux, home.path(), &no_env, &[], &settings).is_empty());
}

#[test]
fn a_relative_environment_path_is_ignored() {
    let home = TempDir::new().unwrap();
    write(&home.path().join(".cargo/registry/cache/a"), 5);
    let relative_env = |name: &str| (name == "CARGO_HOME").then(|| OsString::from("elsewhere"));

    let places = catalog(
        Os::Linux,
        home.path(),
        &relative_env,
        &[],
        &SpaceSettings::default(),
    );

    assert_eq!(ids(&places), [CatalogId::CargoRegistryCache]);
    assert_eq!(places[0].path, home.path().join(".cargo/registry/cache"));
}

#[test]
fn catalog_off_and_never_touch_remove_entries() {
    let home = TempDir::new().unwrap();
    let rust = project(home.path(), "rust-app", true);
    write(&home.path().join(".bun/install/cache/a"), 5);
    write(&home.path().join(".npm/_cacache/a"), 5);
    let settings = SpaceSettings {
        catalog_off: vec!["bun".to_owned()],
        never_touch: vec![home.path().join("rust-app")],
        ..SpaceSettings::default()
    };

    let places = catalog(Os::Linux, home.path(), &no_env, &[rust], &settings);

    assert_eq!(ids(&places), [CatalogId::Npm]);
}

#[test]
fn an_own_regenerable_folder_is_added_unless_it_is_never_touched() {
    let home = TempDir::new().unwrap();
    let own = home.path().join("renders");
    write(&own.join("a"), 5);
    let mut settings = SpaceSettings {
        own_regenerable: vec![own.clone()],
        ..SpaceSettings::default()
    };
    let places = catalog(Os::Linux, home.path(), &no_env, &[], &settings);
    assert_eq!(ids(&places), [CatalogId::OwnRegenerable]);

    settings.never_touch = vec![home.path().to_path_buf()];
    assert!(catalog(Os::Linux, home.path(), &no_env, &[], &settings).is_empty());
}

#[cfg(unix)]
#[test]
fn a_folder_reached_through_a_symlink_into_a_protected_folder_is_never_touched() {
    let home = TempDir::new().unwrap();
    let protected = home.path().join("Documents");
    write(&protected.join("builds/foo/a"), 5);
    std::os::unix::fs::symlink(protected.join("builds"), home.path().join("link")).unwrap();
    let settings = SpaceSettings {
        own_regenerable: vec![home.path().join("link/foo")],
        never_touch: vec![protected.clone()],
        ..SpaceSettings::default()
    };
    assert!(catalog(Os::Linux, home.path(), &no_env, &[], &settings).is_empty());
    assert!(ncrs_space::touches_protected(
        &home.path().join("link/foo"),
        &[protected],
    ));
}

#[test]
fn known_app_caches_come_from_the_system_cache_folder_by_name() {
    let home = TempDir::new().unwrap();
    write(&home.path().join("Library/Caches/ms-playwright/a"), 5);
    write(&home.path().join("Library/Caches/SomeOtherApp/a"), 5);
    write(&home.path().join("Library/Caches/Homebrew/a"), 5);

    let places = catalog(
        Os::MacOs,
        home.path(),
        &no_env,
        &[],
        &SpaceSettings::default(),
    );

    let mut found = ids(&places);
    found.sort_by_key(|id| id.name());
    assert_eq!(
        found,
        [CatalogId::Homebrew, CatalogId::AppCache("ms-playwright")]
    );
}

#[test]
fn windows_reads_local_app_data_and_takes_only_week_old_temp_files() {
    let home = TempDir::new().unwrap();
    let local = home.path().join("AppData/Local");
    let temp = home.path().join("Temp");
    write(&local.join("pip/Cache/a"), 5);
    write(&temp.join("old.tmp"), 5);
    write(&temp.join("new.tmp"), 5);
    let old = std::fs::File::options()
        .write(true)
        .open(temp.join("old.tmp"))
        .unwrap();
    old.set_modified(SystemTime::now() - Duration::from_secs(8 * 24 * 60 * 60))
        .unwrap();
    let local_value = local.clone();
    let temp_value = temp.clone();
    let env = move |name: &str| match name {
        "LOCALAPPDATA" => Some(local_value.clone().into_os_string()),
        "TEMP" => Some(temp_value.clone().into_os_string()),
        _ => None,
    };

    let places = catalog(
        Os::Windows,
        home.path(),
        &env,
        &[],
        &SpaceSettings::default(),
    );

    assert_eq!(ids(&places), [CatalogId::Pip, CatalogId::WinTempOld]);
    assert_eq!(places[1].path, temp.join("old.tmp"));
}

fn old(path: &Path, days: u64) {
    let then = SystemTime::now() - Duration::from_secs(days * 24 * 3600);
    #[cfg(windows)]
    let file = {
        use std::os::windows::fs::OpenOptionsExt as _;
        // Setting times needs write access, and a folder opens only with backup semantics.
        const FILE_FLAG_BACKUP_SEMANTICS: u32 = 0x0200_0000;
        std::fs::File::options()
            .write(true)
            .custom_flags(FILE_FLAG_BACKUP_SEMANTICS)
            .open(path)
            .unwrap()
    };
    #[cfg(not(windows))]
    let file = std::fs::File::open(path).unwrap();
    file.set_modified(then).unwrap();
}

#[test]
fn a_protected_folder_inside_an_own_regenerable_folder_keeps_it_out() {
    let home = TempDir::new().unwrap();
    let own = home.path().join("proj/build");
    write(&own.join("keep/a"), 5);
    let settings = SpaceSettings {
        own_regenerable: vec![own.clone()],
        never_touch: vec![own.join("keep")],
        ..SpaceSettings::default()
    };

    assert!(catalog(Os::Linux, home.path(), &no_env, &[], &settings).is_empty());
}

#[test]
fn windows_playwright_and_go_build_caches_lie_directly_in_local_app_data() {
    let home = TempDir::new().unwrap();
    let local = home.path().join("AppData/Local");
    write(&local.join("ms-playwright/a"), 5);
    write(&local.join("go-build/a"), 5);
    let local_value = local.clone();
    let env = move |name: &str| match name {
        "LOCALAPPDATA" => Some(local_value.clone().into_os_string()),
        _ => None,
    };

    let places = catalog(
        Os::Windows,
        home.path(),
        &env,
        &[],
        &SpaceSettings::default(),
    );

    let mut found = ids(&places);
    found.sort_by_key(|id| id.name());
    assert_eq!(
        found,
        [
            CatalogId::AppCache("go-build"),
            CatalogId::AppCache("ms-playwright")
        ]
    );
}

/// A repository with a `.git/worktrees/<name>/gitdir` entry for each of `worktrees`.
fn repo_with_worktrees(root: &Path, name: &str, worktrees: &[&str]) -> PathBuf {
    let repo = root.join(name);
    for worktree in worktrees {
        let admin = repo.join(".git/worktrees").join(worktree);
        std::fs::create_dir_all(&admin).unwrap();
        let folder = root.join(".wt").join(worktree);
        std::fs::create_dir_all(&folder).unwrap();
        std::fs::write(admin.join("gitdir"), format!("{}/.git\n", folder.display())).unwrap();
    }
    std::fs::create_dir_all(repo.join(".git")).unwrap();
    repo
}

#[test]
fn build_folders_of_merged_or_removed_worktrees_are_listed_as_old_ones() {
    let home = TempDir::new().unwrap();
    let repo = repo_with_worktrees(home.path(), "ncrs", &["done", "busy"]);
    let target = home.path().join(".cargo-target");
    for name in ["ncrs", "ncrs-done", "ncrs-busy", "ncrs-gone", "other-thing"] {
        write(&target.join(name).join("debug/out"), 10);
    }
    let merged = [home.path().join(".wt/done")];

    let places = ncrs_space::catalog_for(
        Os::Linux,
        home.path(),
        &no_env,
        &[repo],
        &SpaceSettings::default(),
        &merged,
    );

    let id_of = |name: &str| {
        places
            .iter()
            .find(|place| place.path == target.join(name))
            .map(|place| place.id)
    };
    assert_eq!(id_of("ncrs"), Some(CatalogId::CargoTarget));
    assert_eq!(id_of("ncrs-busy"), Some(CatalogId::CargoTarget));
    assert_eq!(id_of("ncrs-done"), Some(CatalogId::CargoTargetHome));
    assert_eq!(id_of("ncrs-gone"), Some(CatalogId::CargoTargetHome));
    assert_eq!(id_of("other-thing"), Some(CatalogId::CargoTarget));
    assert!(places.iter().all(|place| place.path != target));
    assert!(places
        .iter()
        .find(|place| place.id == CatalogId::CargoTargetHome)
        .unwrap()
        .tools
        .contains(&"cargo"));
}

#[test]
fn a_shared_folder_that_is_one_target_stays_one_entry() {
    let home = TempDir::new().unwrap();
    let target = home.path().join(".cargo-target");
    write(&target.join("debug/out"), 10);

    let places = catalog(
        Os::Linux,
        home.path(),
        &no_env,
        &[],
        &SpaceSettings::default(),
    );

    assert_eq!(ids(&places), [CatalogId::CargoTarget]);
    assert_eq!(places[0].path, target);
}

#[test]
fn node_modules_untouched_for_90_days_is_listed_only_when_switched_on() {
    let home = TempDir::new().unwrap();
    let stale = home.path().join("stale");
    write(&stale.join("package.json"), 2);
    write(&stale.join("node_modules/dep/index.js"), 10);
    let fresh = home.path().join("fresh");
    write(&fresh.join("package.json"), 2);
    write(&fresh.join("node_modules/dep/index.js"), 10);
    let no_manifest = home.path().join("no-manifest");
    write(&no_manifest.join("node_modules/dep/index.js"), 10);
    for folder in [&stale, &no_manifest] {
        old(&folder.join("node_modules"), 120);
    }
    old(&stale.join("package.json"), 120);
    old(&no_manifest.join("node_modules"), 120);
    let repos = [stale.clone(), fresh, no_manifest];
    let on = SpaceSettings {
        catalog_off: Vec::new(),
        ..SpaceSettings::default()
    };

    let default_places = catalog(
        Os::Linux,
        home.path(),
        &no_env,
        &repos,
        &SpaceSettings::default(),
    );
    let places = catalog(Os::Linux, home.path(), &no_env, &repos, &on);

    assert!(default_places.is_empty());
    assert_eq!(ids(&places), [CatalogId::NodeModulesStale]);
    assert_eq!(places[0].path, stale.join("node_modules"));
}

#[test]
fn a_changed_lock_file_keeps_node_modules_out() {
    let home = TempDir::new().unwrap();
    let project = home.path().join("app");
    write(&project.join("package.json"), 2);
    write(&project.join("yarn.lock"), 2);
    write(&project.join("node_modules/dep/index.js"), 10);
    old(&project.join("node_modules"), 120);
    old(&project.join("package.json"), 120);
    let on = SpaceSettings {
        catalog_off: Vec::new(),
        ..SpaceSettings::default()
    };

    let places = catalog(Os::Linux, home.path(), &no_env, &[project], &on);

    assert!(places.is_empty());
}

#[test]
fn the_chrome_cache_is_listed_and_held_by_chrome() {
    let home = TempDir::new().unwrap();
    write(&home.path().join("Library/Caches/Google/Chrome/x"), 10);

    let places = catalog(
        Os::MacOs,
        home.path(),
        &no_env,
        &[],
        &SpaceSettings::default(),
    );

    assert_eq!(ids(&places), [CatalogId::AppCache("Google")]);
    assert!(places[0].tools.contains(&"Google Chrome"));
}

#[test]
fn the_project_of_a_build_folder_is_named() {
    use ncrs_space::cargo_project_name;
    assert_eq!(
        cargo_project_name(Path::new("/code/ncrs/target")).as_deref(),
        Some("ncrs")
    );
    assert_eq!(
        cargo_project_name(Path::new("/home/a/.cargo-target/ncrs-a")).as_deref(),
        Some("ncrs-a")
    );
    assert_eq!(cargo_project_name(Path::new("/home/a/.cargo-target")), None);
}

#[test]
fn every_catalog_kind_says_what_makes_it_again() {
    assert_eq!(CatalogId::CargoTarget.regenerated_by(), "cargo build");
    assert_eq!(CatalogId::CargoTargetHome.regenerated_by(), "cargo build");
    assert_eq!(CatalogId::Yarn.regenerated_by(), "yarn install");
    assert_eq!(CatalogId::NodeModulesStale.name(), "node-modules-stale");
}
