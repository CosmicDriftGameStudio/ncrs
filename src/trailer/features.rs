//! The feature scenes of the hero cut after Filing: search over the paperwork, mail,
//! Free up space and the file manager with an archive and a server. They show the same
//! sample data as the store pictures, at the size of the trailer window.

use iced::keyboard::key::Named;
use ncrs_i18n::Language;

use super::{Focus, Recorder};
use crate::screenshot_scenes::{dense_document_search, store_space_tab};
use crate::screenshot_tests::{archive_and_server, mail_page, paperwork, space_page};
use crate::trailer_data::{dense_showcase_app, FRAME_SIZE};

const WHOLE_TAB: Focus = Focus::new(0.0, 60.0, 1920.0, 1020.0);
const LANGUAGE: Language = Language::English;

pub(in crate::trailer) fn documents_search(recorder: &mut Recorder) {
    recorder.begin_scene(
        "find",
        "Find any invoice",
        "Filters and a sum · scans included",
    );
    let base = paperwork(dense_showcase_app(), LANGUAGE);
    recorder.show_app(dense_document_search(base, LANGUAGE).in_language(LANGUAGE));
    recorder.aim(WHOLE_TAB);
    recorder.frame(3.2);
}

pub(in crate::trailer) fn mail(recorder: &mut Recorder) {
    recorder.begin_scene(
        "mail",
        "Mail attachments, filed",
        "Into your paperwork folders",
    );
    let base = paperwork(dense_showcase_app(), LANGUAGE);
    recorder.show_app(mail_page(base, LANGUAGE).with_window_size_for_test(FRAME_SIZE));
    recorder.aim(WHOLE_TAB);
    recorder.frame(3.2);
}

pub(in crate::trailer) fn space(recorder: &mut Recorder) {
    recorder.begin_scene("space", "Free up space", "The safe part, in one go");
    recorder.show_app(
        space_page(dense_showcase_app(), store_space_tab(LANGUAGE))
            .with_window_size_for_test(FRAME_SIZE),
    );
    recorder.aim(WHOLE_TAB);
    recorder.frame(3.2);
}

pub(in crate::trailer) fn files(recorder: &mut Recorder) {
    recorder.begin_scene(
        "files",
        "Two panels",
        "Archives and servers open like folders",
    );
    recorder.show_app(archive_and_server(LANGUAGE));
    recorder.frame(1.2);
    recorder.plain(Named::ArrowDown, 0.25);
    recorder.plain(Named::ArrowDown, 0.25);
    recorder.plain(Named::Tab, 0.6);
    recorder.plain(Named::ArrowDown, 0.25);
    recorder.plain(Named::ArrowDown, 0.25);
    recorder.frame(1.0);
}
