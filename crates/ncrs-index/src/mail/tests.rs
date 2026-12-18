use std::path::{Path, PathBuf};
use std::time::UNIX_EPOCH;

use chrono::{TimeZone as _, Utc};

use super::*;
use crate::model::{DocumentStatus, FileStamp, QuerySpec};
use crate::test_support::{new_document, plain_index};

const SHARED_SEED: u8 = 9;

fn place(folder: &str, uid: u32) -> MailPlace {
    MailPlace {
        account: "work".to_owned(),
        folder: folder.to_owned(),
        uidvalidity: 7,
        uid,
    }
}

fn mail(seed: u8, folder: &str, uid: u32) -> NewMail {
    NewMail {
        hash: ContentHash([seed; 32]),
        place: place(folder, uid),
        message_id: Some(format!("<{seed}@example.org>")),
        references: Vec::new(),
        sender: "Ada <ada@example.org>".to_owned(),
        recipients: "me@example.org".to_owned(),
        subject: format!("Invoice {seed}"),
        sent_at: Some(
            Utc.with_ymd_and_hms(2026, 5, u32::from(seed), 8, 0, 0)
                .unwrap(),
        ),
        flags: "\\Seen".to_owned(),
        received_at: Utc.with_ymd_and_hms(2026, 5, 20, 8, 0, 0).unwrap(),
        text: "Please pay the rent".to_owned(),
    }
}

fn stamp(size: u64) -> FileStamp {
    FileStamp {
        size,
        mtime: UNIX_EPOCH,
    }
}

struct Shared {
    _dir: tempfile::TempDir,
    index: Index,
    file: DocumentId,
    mail: DocumentId,
    attachment: DocumentId,
}

fn a_file_a_mail_and_an_attachment_with_one_hash() -> Shared {
    let (dir, mut index) = plain_index();
    let file = index.insert_document(&new_document(SHARED_SEED)).unwrap();
    index
        .set_document_text(file, "Please pay the rent")
        .unwrap();
    let mail_id = index
        .insert_mail(&mail(SHARED_SEED, "INBOX", 1))
        .unwrap()
        .id;
    let attachment = index
        .link_attachment(
            mail_id,
            "2",
            "rent.pdf",
            &ContentHash([SHARED_SEED; 32]),
            10,
            "",
        )
        .unwrap();
    Shared {
        _dir: dir,
        index,
        file,
        mail: mail_id,
        attachment,
    }
}

#[test]
fn lookups_searches_and_queries_never_return_a_mail_or_an_attachment() {
    let Shared {
        index,
        file,
        mail,
        attachment,
        ..
    } = a_file_a_mail_and_an_attachment_with_one_hash();
    let hash = ContentHash([SHARED_SEED; 32]);

    assert_eq!(index.document_by_hash(&hash).unwrap().unwrap().id, file);
    assert!(index.document(mail).unwrap().is_none());
    assert!(index.document(attachment).unwrap().is_none());
    assert_eq!(
        index.documents_with_status(DocumentStatus::New).unwrap(),
        [file]
    );
    assert_eq!(index.search_text("rent", 10).unwrap(), [file]);
    assert_eq!(index.search_text_prefix("ren", 10).unwrap(), [file]);
    let everything = QuerySpec::default();
    assert_eq!(index.run_query(&everything).unwrap().len(), 1);
    assert_eq!(index.count_query(&everything).unwrap(), 1);
    let by_text = QuerySpec {
        full_text: Some("rent".to_owned()),
        ..QuerySpec::default()
    };
    assert_eq!(index.run_query(&by_text).unwrap().len(), 1);
    assert_eq!(index.count_query(&by_text).unwrap(), 1);
    assert_eq!(
        index
            .run_present_query_under(&by_text, None, 10)
            .unwrap()
            .len(),
        1
    );
    assert_eq!(index.text_snippets(&[file], "rent").unwrap().len(), 1);
}

#[test]
fn counts_and_folder_readers_never_count_a_mail_or_an_attachment() {
    let Shared { index, .. } = a_file_a_mail_and_an_attachment_with_one_hash();
    let directory = Path::new("inbox");

    let counts = index.hermes_counts().unwrap();
    assert_eq!(counts.inbox.new, 1);
    assert_eq!(counts.archive.new, 0);
    assert_eq!(counts.archive_documents, 0);
    assert!(index.documents_without_text().unwrap().is_empty());
    assert!(index.tag_tally().unwrap().own.is_empty());

    assert_eq!(index.documents_beneath(directory).unwrap().len(), 1);
    assert_eq!(index.documents_under(directory).unwrap().len(), 1);
    assert_eq!(index.known_paths_under(directory).unwrap().len(), 1);
    assert_eq!(index.document_texts_beneath(directory).unwrap().len(), 1);
    assert_eq!(index.ai_coverage_beneath(directory).unwrap().0, 1);
    assert_eq!(index.document_states_in(directory).unwrap().len(), 1);
    let folders = [PathBuf::from("inbox")];
    assert_eq!(index.deep_status_counts_under(&folders).unwrap()[0].new, 1);
    assert_eq!(
        index.direct_status_counts_under(&folders).unwrap()[0].new,
        1
    );
}

#[test]
fn a_file_may_have_the_hash_of_an_attachment_that_was_indexed_first() {
    let (_dir, mut index) = plain_index();
    let inserted = index.insert_mail(&mail(1, "INBOX", 1)).unwrap();
    index
        .link_attachment(
            inserted.id,
            "2",
            "rent.pdf",
            &ContentHash([SHARED_SEED; 32]),
            10,
            "text",
        )
        .unwrap();

    let file = index.insert_document(&new_document(SHARED_SEED)).unwrap();

    assert_eq!(
        index
            .document_by_hash(&ContentHash([SHARED_SEED; 32]))
            .unwrap()
            .unwrap()
            .id,
        file
    );
}

#[test]
fn the_same_pdf_in_two_mails_is_one_attachment_document_and_two_links() {
    let (_dir, mut index) = plain_index();
    let first = index.insert_mail(&mail(1, "INBOX", 1)).unwrap().id;
    let second = index.insert_mail(&mail(2, "INBOX", 2)).unwrap().id;
    let hash = ContentHash([SHARED_SEED; 32]);

    let in_first = index
        .link_attachment(first, "2", "bill.pdf", &hash, 10, "bill text")
        .unwrap();
    let in_second = index
        .link_attachment(second, "3", "copy.pdf", &hash, 10, "bill text")
        .unwrap();

    assert_eq!(in_first, in_second);
    let conn = index.connection();
    let rows: i64 = conn
        .query_row(
            "SELECT count(*) FROM document WHERE origin_kind = 'attachment'",
            [],
            |row| row.get(0),
        )
        .unwrap();
    assert_eq!(rows, 1);
    assert_eq!(
        index.attachments_of(first).unwrap()[0].file_name,
        "bill.pdf"
    );
    assert_eq!(
        index.attachments_of(second).unwrap()[0].file_name,
        "copy.pdf"
    );
    assert_eq!(
        index.document_text(in_first).unwrap().as_deref(),
        Some("bill text")
    );
}

#[test]
fn a_mail_with_two_labels_is_one_document_with_two_places() {
    let (_dir, mut index) = plain_index();

    let first = index.insert_mail(&mail(1, "INBOX", 10)).unwrap();
    let second = index.insert_mail(&mail(1, "Invoices", 4)).unwrap();

    assert!(first.is_new);
    assert!(!second.is_new);
    assert_eq!(first.id, second.id);
    assert_eq!(
        index.mail_places(first.id).unwrap(),
        [place("INBOX", 10), place("Invoices", 4)]
    );
    assert_eq!(index.mails_in("work", "Invoices").unwrap().len(), 1);
    assert_eq!(
        index.mails_in("work", "INBOX").unwrap()[0].place,
        place("INBOX", 10)
    );
    index.add_location(first.id, &place("Archive", 2)).unwrap();
    assert_eq!(index.mail_places(first.id).unwrap().len(), 3);
}

#[test]
fn a_mail_gone_from_the_server_keeps_its_header_and_text() {
    let (_dir, mut index) = plain_index();
    let id = index.insert_mail(&mail(1, "INBOX", 1)).unwrap().id;
    let at = Utc.with_ymd_and_hms(2026, 6, 1, 0, 0, 0).unwrap();
    let later = Utc.with_ymd_and_hms(2026, 7, 1, 0, 0, 0).unwrap();

    index.mark_gone(id, at).unwrap();
    index.mark_gone(id, later).unwrap();

    let found = index
        .mail_by_message_id("work", "<1@example.org>")
        .unwrap()
        .unwrap();
    assert_eq!(found.gone_since, Some(at));
    assert_eq!(found.subject, "Invoice 1");
    let text = index.document_text(id).unwrap().unwrap();
    assert!(text.contains("Please pay the rent"));
    assert!(text.contains("Invoice 1"));
    assert!(text.contains("ada@example.org"));
    assert_eq!(index.mails_in("work", "INBOX").unwrap().len(), 1);

    index.clear_gone(id).unwrap();
    assert_eq!(
        index
            .mail_by_message_id("work", "<1@example.org>")
            .unwrap()
            .unwrap()
            .gone_since,
        None
    );
}

#[test]
fn flags_are_replaced_and_places_are_taken_off() {
    let (_dir, mut index) = plain_index();
    let id = index.insert_mail(&mail(1, "INBOX", 1)).unwrap().id;
    index.add_location(id, &place("Label", 1)).unwrap();

    index.update_flags(id, "\\Seen \\Answered").unwrap();
    index.remove_location(id, &place("Label", 1)).unwrap();

    let found = index.mails_in("work", "INBOX").unwrap();
    assert_eq!(found[0].header.flags, "\\Seen \\Answered");
    assert_eq!(index.mail_places(id).unwrap(), [place("INBOX", 1)]);
    assert!(matches!(
        index.update_flags(DocumentId::new(999), ""),
        Err(IndexError::DocumentNotFound(_))
    ));
}

#[test]
fn the_mails_of_a_file_are_found_by_its_hash_also_after_it_was_moved() {
    let (_dir, mut index) = plain_index();
    let file = index.insert_document(&new_document(SHARED_SEED)).unwrap();
    let first = index.insert_mail(&mail(1, "INBOX", 1)).unwrap().id;
    let second = index.insert_mail(&mail(2, "INBOX", 2)).unwrap().id;
    let hash = ContentHash([SHARED_SEED; 32]);
    index
        .link_attachment(first, "2", "a.pdf", &hash, 10, "")
        .unwrap();
    index
        .link_attachment(first, "3", "b.pdf", &hash, 10, "")
        .unwrap();
    index
        .link_attachment(second, "2", "c.pdf", &hash, 10, "")
        .unwrap();

    let before: Vec<_> = index
        .mails_for_file(file)
        .unwrap()
        .into_iter()
        .map(|header| header.id)
        .collect();
    index
        .set_document_path(file, Path::new("archive/2026/rent.pdf"), stamp(10))
        .unwrap();
    let after: Vec<_> = index
        .mails_for_file(file)
        .unwrap()
        .into_iter()
        .map(|header| header.id)
        .collect();

    assert_eq!(before, [first, second]);
    assert_eq!(after, before);
}

#[test]
fn the_origins_of_many_files_come_in_one_lookup_with_the_newest_mail_each() {
    let (_dir, mut index) = plain_index();
    let file = index.insert_document(&new_document(SHARED_SEED)).unwrap();
    let alone = index.insert_document(&new_document(1)).unwrap();
    let older = index.insert_mail(&mail(1, "INBOX", 1)).unwrap().id;
    let newer = index.insert_mail(&mail(2, "INBOX", 2)).unwrap().id;
    let hash = ContentHash([SHARED_SEED; 32]);
    index
        .link_attachment(older, "2", "a.pdf", &hash, 10, "")
        .unwrap();
    index
        .link_attachment(newer, "2", "a.pdf", &hash, 10, "")
        .unwrap();
    let path_of = |id| index.document(id).unwrap().unwrap().path;
    let (with_mail, without_mail) = (path_of(file), path_of(alone));

    let origins = index
        .mail_origins_of_paths(&[with_mail.clone(), without_mail, "/not/indexed".into()])
        .unwrap();

    assert_eq!(origins.len(), 1);
    assert_eq!(
        origins[&with_mail],
        index.mail_origin_of_file(file).unwrap().unwrap()
    );
}

#[test]
fn a_file_knows_the_newest_mail_it_came_with() {
    let (_dir, mut index) = plain_index();
    let file = index.insert_document(&new_document(SHARED_SEED)).unwrap();
    let alone = index.insert_document(&new_document(1)).unwrap();
    let older = index.insert_mail(&mail(1, "INBOX", 1)).unwrap().id;
    let newer = index.insert_mail(&mail(2, "INBOX", 2)).unwrap().id;
    let hash = ContentHash([SHARED_SEED; 32]);
    index
        .link_attachment(older, "2", "a.pdf", &hash, 10, "")
        .unwrap();
    index
        .link_attachment(newer, "2", "a.pdf", &hash, 10, "")
        .unwrap();

    let origin = index.mail_origin_of_file(file).unwrap().unwrap();

    assert_eq!(origin.sender, "Ada <ada@example.org>");
    assert_eq!(
        origin.sent_at,
        Some(Utc.with_ymd_and_hms(2026, 5, 2, 8, 0, 0).unwrap())
    );
    assert_eq!(index.mail_origin_of_file(alone).unwrap(), None);
}

#[test]
fn a_file_without_a_mail_has_none_and_a_mail_id_is_no_file() {
    let (_dir, mut index) = plain_index();
    let file = index.insert_document(&new_document(1)).unwrap();
    let mail_id = index.insert_mail(&mail(2, "INBOX", 1)).unwrap().id;

    assert!(index.mails_for_file(file).unwrap().is_empty());
    assert!(index.mails_for_file(mail_id).unwrap().is_empty());
}

#[test]
fn the_sync_state_of_a_folder_is_stored_and_replaced() {
    let (_dir, index) = plain_index();
    assert!(index.mail_sync_state("work", "INBOX").unwrap().is_none());
    let state = MailSyncState {
        account: "work".to_owned(),
        folder: "INBOX".to_owned(),
        uidvalidity: 7,
        last_uid: 40,
        modseq: Some(1_000),
        since_months: Some(3),
    };

    index.save_mail_sync_state(&state).unwrap();
    let newer = MailSyncState {
        last_uid: 55,
        modseq: None,
        ..state.clone()
    };
    index.save_mail_sync_state(&newer).unwrap();

    assert_eq!(index.mail_sync_state("work", "INBOX").unwrap(), Some(newer));
    assert!(index.mail_sync_state("work", "Sent").unwrap().is_none());
}

#[test]
fn a_place_for_a_document_that_is_no_mail_is_refused() {
    let (_dir, index) = plain_index();
    let file = index.insert_document(&new_document(1)).unwrap();

    assert!(matches!(
        index.add_location(file, &place("INBOX", 1)),
        Err(IndexError::DocumentNotFound(missing)) if missing == file
    ));
}

fn query(text: &str) -> MailQuery {
    MailQuery {
        text: text.to_owned(),
        limit: 50,
        ..MailQuery::default()
    }
}

#[test]
fn a_word_of_the_body_finds_the_mail_with_its_header_and_snippet() {
    let (_dir, mut index) = plain_index();
    let id = index.insert_mail(&mail(1, "INBOX", 1)).unwrap().id;
    index.insert_mail(&mail(2, "Archive", 2)).unwrap();

    let hits = index.search_mails(&query("rent")).unwrap();

    assert_eq!(hits.len(), 2);
    let found = hits.iter().find(|hit| hit.id == id).unwrap();
    assert_eq!(found.account, "work");
    assert_eq!(found.folder, "INBOX");
    assert_eq!(found.subject, "Invoice 1");
    assert!(found.snippet.as_deref().unwrap().contains("rent"));
    assert_eq!(hits[0].subject, "Invoice 2", "newest first");
    assert!(index.search_mails(&query("   ")).unwrap().is_empty());
    assert!(index.search_mails(&query("unrelated")).unwrap().is_empty());
}

#[test]
fn the_account_and_the_folder_narrow_the_mails() {
    let (_dir, mut index) = plain_index();
    let inbox = index.insert_mail(&mail(1, "INBOX", 1)).unwrap().id;
    index.insert_mail(&mail(2, "Archive", 2)).unwrap();
    index.add_location(inbox, &place("Label", 5)).unwrap();

    let by_folder = MailQuery {
        folder: Some("Label".to_owned()),
        ..query("rent")
    };
    let in_label = index.search_mails(&by_folder).unwrap();
    assert_eq!(in_label.len(), 1);
    assert_eq!(in_label[0].id, inbox);
    assert_eq!(in_label[0].folder, "Label");

    let other_account = MailQuery {
        account: Some("home".to_owned()),
        ..query("rent")
    };
    assert!(index.search_mails(&other_account).unwrap().is_empty());
}

#[test]
fn a_hit_names_its_attachments_and_has_none_to_recognise_before_they_are_read() {
    let (_dir, mut index) = plain_index();
    let id = index.insert_mail(&mail(1, "INBOX", 1)).unwrap().id;
    let hash = ContentHash([SHARED_SEED; 32]);
    index
        .link_attachment(id, "2", "bill.pdf", &hash, 10, "bill text")
        .unwrap();

    let hits = index.search_mails(&query("rent")).unwrap();

    assert_eq!(hits[0].attachment_names, ["bill.pdf"]);
    assert_eq!(hits[0].filed_to, None);
    assert_eq!(hits[0].recognised, None);
}

#[test]
fn a_mail_gone_from_the_server_is_found_and_says_since_when() {
    let (_dir, mut index) = plain_index();
    let id = index.insert_mail(&mail(1, "INBOX", 1)).unwrap().id;
    let at = Utc.with_ymd_and_hms(2026, 6, 1, 0, 0, 0).unwrap();
    index.mark_gone(id, at).unwrap();

    let hits = index.search_mails(&query("rent")).unwrap();

    assert_eq!(hits[0].gone_since, Some(at));
}

#[test]
fn a_mail_never_shows_up_when_the_origin_is_files() {
    let (_dir, mut index) = plain_index();
    index.insert_mail(&mail(1, "INBOX", 1)).unwrap();
    let by_text = |origin| QuerySpec {
        full_text: Some("rent".to_owned()),
        origin,
        ..QuerySpec::default()
    };

    for origin in [
        ncrs_index_types::Origin::Files,
        ncrs_index_types::Origin::All,
        ncrs_index_types::Origin::Mails,
    ] {
        assert!(index.run_query(&by_text(origin)).unwrap().is_empty());
        assert_eq!(index.count_query(&by_text(origin)).unwrap(), 0);
    }
}

#[test]
fn an_attachment_keeps_the_size_it_was_linked_with() {
    let (_dir, mut index) = plain_index();
    let mail_id = index.insert_mail(&mail(1, "INBOX", 1)).unwrap().id;
    index
        .link_attachment(mail_id, "2", "bill.pdf", &ContentHash([9; 32]), 4096, "")
        .unwrap();

    let attachments = index.attachments_of(mail_id).unwrap();

    assert_eq!(attachments.len(), 1);
    assert_eq!(attachments[0].size, 4096);
}

#[test]
fn a_hit_carries_the_size_of_its_attachments_and_their_tags() {
    let (_dir, mut index) = plain_index();
    let id = index.insert_mail(&mail(1, "INBOX", 1)).unwrap().id;
    let hash = ContentHash([SHARED_SEED; 32]);
    index
        .link_attachment(id, "2", "bill.pdf", &hash, 1_500, "bill text")
        .unwrap();
    index
        .connection()
        .execute_batch(
            "INSERT INTO tag (name, name_key) VALUES ('Strom', 'strom');
             INSERT INTO document_tag (document_id, tag_id, automatic)
             SELECT attachment_document_id, (SELECT id FROM tag WHERE name = 'Strom'), 1
             FROM mail_attachment;",
        )
        .unwrap();

    let hits = index.search_mails(&query("rent")).unwrap();

    assert_eq!(hits[0].size, Some(1_500));
    assert_eq!(hits[0].tags, ["Strom"]);
}

#[test]
fn only_a_mail_the_server_lost_can_be_removed_from_the_index() {
    let (_dir, mut index) = plain_index();
    let kept = index.insert_mail(&mail(1, "INBOX", 1)).unwrap().id;
    let lost = index.insert_mail(&mail(2, "INBOX", 2)).unwrap().id;
    index
        .mark_gone(lost, Utc.with_ymd_and_hms(2026, 6, 1, 0, 0, 0).unwrap())
        .unwrap();

    assert!(!index.remove_gone_mail(kept).unwrap());
    assert!(index.remove_gone_mail(lost).unwrap());
    assert!(!index.remove_gone_mail(lost).unwrap());

    let found = index.search_mails(&query("rent")).unwrap();
    assert_eq!(found.iter().map(|hit| hit.id).collect::<Vec<_>>(), [kept]);
    assert!(index.mail_places(lost).unwrap().is_empty());
}

#[test]
fn leaving_a_folder_out_removes_its_mails_and_keeps_the_ones_that_lie_elsewhere_too() {
    let (_dir, mut index) = plain_index();
    let only_archive = index.insert_mail(&mail(1, "Archiv", 1)).unwrap().id;
    let in_both = index.insert_mail(&mail(2, "Archiv", 2)).unwrap().id;
    index.insert_mail(&mail(2, "INBOX", 7)).unwrap();
    let inbox = index.insert_mail(&mail(3, "INBOX", 3)).unwrap().id;

    assert_eq!(index.remove_folder_mails("work", "Archiv").unwrap(), 1);

    assert!(index.mail_places(only_archive).unwrap().is_empty());
    assert_eq!(
        index.mail_places(in_both).unwrap().len(),
        1,
        "the other place stays"
    );
    assert_eq!(index.mail_places(inbox).unwrap().len(), 1);
    assert!(index.mails_in("work", "Archiv").unwrap().is_empty());
    assert_eq!(index.remove_folder_mails("work", "Archiv").unwrap(), 0);
}

#[test]
fn a_mail_found_in_another_folder_is_no_longer_marked_gone() {
    let (_dir, mut index) = plain_index();
    let at = Utc.with_ymd_and_hms(2026, 6, 1, 0, 0, 0).unwrap();
    let moved = index.insert_mail(&mail(1, "INBOX", 1)).unwrap().id;
    let undone = index.insert_mail(&mail(2, "INBOX", 2)).unwrap().id;
    index.mark_gone(moved, at).unwrap();
    index.mark_gone(undone, at).unwrap();

    index.insert_mail(&mail(1, "Archiv", 5)).unwrap();
    index.add_location(undone, &place("Archiv", 6)).unwrap();

    for id in [moved, undone] {
        let header = index.mails_in("work", "Archiv").unwrap();
        let found = header.iter().find(|entry| entry.header.id == id).unwrap();
        assert!(found.header.gone_since.is_none());
    }
}

fn header_of(index: &Index, id: DocumentId) -> MailHeader {
    index.mail_header(id).unwrap().unwrap()
}

#[test]
fn the_references_chain_of_a_new_mail_is_stored_and_read_back_in_order() {
    let (_dir, mut index) = plain_index();
    let mut with_chain = mail(1, "INBOX", 1);
    with_chain.references = vec!["a@x".to_owned(), "b@x".to_owned()];
    let without_chain = mail(2, "INBOX", 2);

    let first = index.insert_mail(&with_chain).unwrap().id;
    let second = index.insert_mail(&without_chain).unwrap().id;

    assert_eq!(
        header_of(&index, first).references,
        Some(vec!["a@x".to_owned(), "b@x".to_owned()])
    );
    assert_eq!(header_of(&index, second).references, Some(Vec::new()));
}

#[test]
fn a_second_insert_of_the_same_hash_fills_only_a_chain_that_was_never_read() {
    let (_dir, mut index) = plain_index();
    let first = index.insert_mail(&mail(1, "INBOX", 1)).unwrap().id;
    index.forget_mail_references().unwrap();
    assert_eq!(header_of(&index, first).references, None);

    let mut again = mail(1, "Archiv", 5);
    again.references = vec!["a@x".to_owned()];
    index.insert_mail(&again).unwrap();
    assert_eq!(
        header_of(&index, first).references,
        Some(vec!["a@x".to_owned()])
    );

    again.references = vec!["other@x".to_owned()];
    index.insert_mail(&again).unwrap();
    assert_eq!(
        header_of(&index, first).references,
        Some(vec!["a@x".to_owned()])
    );
}

#[test]
fn set_mail_references_writes_only_where_the_chain_is_null() {
    let (_dir, mut index) = plain_index();
    let id = index.insert_mail(&mail(1, "INBOX", 1)).unwrap().id;
    index.forget_mail_references().unwrap();

    index.set_mail_references(id, &[]).unwrap();
    assert_eq!(header_of(&index, id).references, Some(Vec::new()));

    index.set_mail_references(id, &["a@x".to_owned()]).unwrap();
    assert_eq!(header_of(&index, id).references, Some(Vec::new()));
}

#[test]
fn attachments_are_counted_per_mail_of_a_folder_in_one_query() {
    let (_dir, mut index) = plain_index();
    let with_two = index.insert_mail(&mail(1, "INBOX", 1)).unwrap().id;
    let with_one = index.insert_mail(&mail(2, "INBOX", 2)).unwrap().id;
    let without = index.insert_mail(&mail(3, "INBOX", 3)).unwrap().id;
    let elsewhere = index.insert_mail(&mail(4, "Archive", 1)).unwrap().id;
    for (mail_id, part, seed) in [
        (with_two, "2", 1),
        (with_two, "3", 2),
        (with_one, "2", 3),
        (elsewhere, "2", 4),
    ] {
        index
            .link_attachment(mail_id, part, "a.pdf", &ContentHash([seed; 32]), 10, "")
            .unwrap();
    }

    // The same mail twice in one folder.
    index
        .connection()
        .execute(
            "INSERT INTO mail_location (document_id, account, folder, uidvalidity, uid)
             VALUES (?1, 'work', 'INBOX', 1, 99)",
            [with_two.get()],
        )
        .unwrap();

    let counts = index.attachment_counts_in("work", "INBOX").unwrap();

    assert_eq!(counts.get(&with_two), Some(&2));
    assert_eq!(counts.get(&with_one), Some(&1));
    assert_eq!(counts.get(&without), None);
    assert_eq!(counts.get(&elsewhere), None);
}
