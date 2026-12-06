//! The "git" and "repos" scenes of the trailer: the history and a diff of a made-up
//! repository, then the clean-up over every repository, as the Mac App Store build shows
//! them: read only.

use iced::keyboard::{key::Named, Key, Modifiers};
use ncrs_i18n::Language;

use super::{Focus, Recorder};
use crate::repos_scene::repos_tab;
use crate::screenshot_scenes::Scenes;
use crate::trailer_data::dense_showcase_app;

const WHOLE_TAB: Focus = Focus::new(0.0, 60.0, 1920.0, 1020.0);
const REPOS_PER_MARK: usize = 3;

pub(in crate::trailer) fn git(recorder: &mut Recorder) {
    recorder.begin_scene(
        "git",
        "Git, built in",
        "History and diffs in the same window",
    );
    let scenes = Scenes::new(Language::English);
    recorder.show_app(
        dense_showcase_app()
            .in_sandbox_build_for_test()
            .showing_git_for_test(scenes.git_read_only_with_diff()),
    );
    recorder.aim(WHOLE_TAB);
    recorder.frame(3.2);
}

pub(in crate::trailer) fn repos(recorder: &mut Recorder) {
    recorder.begin_scene(
        "repos",
        "Repositories clean-up",
        "Merged branches and worktrees, every repository",
    );
    recorder.show_app(
        dense_showcase_app()
            .showing_repos_for_test(repos_tab(Language::English))
            .in_sandbox_build_for_test(),
    );
    recorder.aim(WHOLE_TAB);
    recorder.frame(1.4);

    recorder.press(
        Key::Character("k".into()),
        Modifiers::COMMAND | Modifiers::SHIFT,
        1.2,
    );
    for _ in 0..REPOS_PER_MARK {
        recorder.plain(Named::ArrowDown, 0.3);
    }
    for _ in 0..REPOS_PER_MARK {
        recorder.press(Key::Named(Named::Space), Modifiers::default(), 0.4);
        recorder.plain(Named::ArrowDown, 0.3);
    }
    recorder.frame(1.6);
}
