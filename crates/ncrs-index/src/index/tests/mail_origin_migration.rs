use super::super::*;
use super::keys::*;
use super::releases::*;
use crate::key_store::InMemoryKeyStore;
use rusqlite::Connection;
use std::path::PathBuf;
use tempfile::TempDir;

/// Steps before the mail one: it is the 38th.
const STEPS_BEFORE_MAIL: usize = 37;

type Row = (i64, Vec<u8>, Option<String>, bool);

fn count(conn: &Connection, from: &str) -> i64 {
    conn.query_row(&format!("SELECT count(*) FROM {from}"), [], |row| {
        row.get(0)
    })
    .unwrap()
}

fn documents(conn: &Connection) -> Vec<Row> {
    conn.prepare("SELECT id, hash, path, has_text FROM document ORDER BY id")
        .unwrap()
        .query_map([], |row| {
            Ok((row.get(0)?, row.get(1)?, row.get(2)?, row.get(3)?))
        })
        .unwrap()
        .map(Result::unwrap)
        .collect()
}

fn insert_raw(conn: &Connection, hash: &[u8], path: Option<&str>, origin_kind: &str) -> bool {
    conn.execute(
        "INSERT INTO document (hash, path, source, received_at, status, origin_kind)
         VALUES (?1, ?2, 'mail', 0, 'new', ?3)",
        rusqlite::params![hash, path, origin_kind],
    )
    .is_ok()
}

/// The 1.7.0 fixture with every step but the mail one, so the test sees what
/// that step does to rows an older release wrote.
fn before_the_mail_step() -> (TempDir, PathBuf, InMemoryKeyStore, Vec<Row>) {
    let (dir, path, store) = copy_of_the_v1_7_0_index();
    let index =
        Index::open_with_migrations(&path, &store, &MIGRATIONS[..STEPS_BEFORE_MAIL]).unwrap();
    let rows = documents(&index.conn);
    drop(index);
    (dir, path, store, rows)
}

#[test]
fn the_step_keeps_ids_texts_and_everything_that_points_at_a_document() {
    let (_dir, path, store, before) = before_the_mail_step();
    assert!(!before.is_empty());
    let counted = [
        "document_text",
        "document_tag",
        "review_entry",
        "document_field_origin",
    ];
    let counts_before: Vec<i64> = {
        let index =
            Index::open_with_migrations(&path, &store, &MIGRATIONS[..STEPS_BEFORE_MAIL]).unwrap();
        counted
            .iter()
            .map(|from| count(&index.conn, from))
            .collect()
    };

    let index = Index::open_with_migrations(&path, &store, MIGRATIONS).unwrap();
    let conn = &index.conn;

    assert_eq!(user_version(&index), latest_version());
    assert_eq!(documents(conn), before);
    let counts_after: Vec<i64> = counted.iter().map(|from| count(conn, from)).collect();
    assert_eq!(counts_after, counts_before);
    assert_eq!(
        count(conn, "document WHERE origin_kind = 'file'"),
        i64::try_from(before.len()).unwrap()
    );
    for name in [
        "document_by_path",
        "document_text_follows_document",
        "mail_header_by_message_id",
    ] {
        assert_eq!(
            count(conn, &format!("sqlite_master WHERE name = '{name}'")),
            1
        );
    }
    for table in [
        "mail_header",
        "mail_location",
        "mail_attachment",
        "mail_sync_state",
    ] {
        assert_eq!(count(conn, table), 0, "{table}");
    }
    let mut check = conn.prepare("PRAGMA foreign_key_check").unwrap();
    assert!(check.query([]).unwrap().next().unwrap().is_none());
}

fn delete_before_the_mail_step(path: &std::path::Path, store: &InMemoryKeyStore, id: i64) {
    let index = Index::open_with_migrations(path, store, &MIGRATIONS[..STEPS_BEFORE_MAIL]).unwrap();
    index
        .conn
        .execute("DELETE FROM document WHERE id = ?1", [id])
        .unwrap();
}

#[test]
fn the_id_of_a_deleted_newest_document_is_not_given_out_again() {
    let (_dir, path, store, before) = before_the_mail_step();
    let newest = before.last().unwrap().0;
    delete_before_the_mail_step(&path, &store, newest);

    let index = Index::open_with_migrations(&path, &store, MIGRATIONS).unwrap();
    assert!(insert_raw(&index.conn, &[210; 32], Some("new.pdf"), "file"));

    let given = index.conn.last_insert_rowid();
    assert!(given > newest, "{given} must be above {newest}");
}

#[test]
fn text_search_and_the_delete_trigger_still_work_on_the_old_documents() {
    let (_dir, path, store, before) = before_the_mail_step();
    let index = Index::open_with_migrations(&path, &store, MIGRATIONS).unwrap();
    let conn = &index.conn;
    let (id, body): (i64, String) = conn
        .query_row(
            "SELECT d.id, t.body FROM document d JOIN document_text t ON t.rowid = d.id
             WHERE d.origin_kind = 'file' AND d.missing_since IS NULL ORDER BY d.id LIMIT 1",
            [],
            |row| Ok((row.get(0)?, row.get(1)?)),
        )
        .unwrap();
    let word = body
        .split(|character: char| !character.is_alphanumeric())
        .find(|part| part.len() >= 4)
        .unwrap();

    let found = index.search_text(word, 1000).unwrap();
    assert!(found.iter().any(|found_id| found_id.get() == id));

    conn.execute("DELETE FROM document WHERE id = ?1", [id])
        .unwrap();
    assert_eq!(count(conn, &format!("document_text WHERE rowid = {id}")), 0);
    assert_eq!(
        count(conn, "document"),
        i64::try_from(before.len()).unwrap() - 1
    );
}

#[test]
fn the_hash_is_unique_per_origin_and_a_file_still_needs_a_path() {
    let (_dir, path, store, before) = before_the_mail_step();
    let index = Index::open_with_migrations(&path, &store, MIGRATIONS).unwrap();
    let conn = &index.conn;
    let file_hash = &before[0].1;

    assert!(!insert_raw(conn, file_hash, Some("copy.pdf"), "file"));
    assert!(insert_raw(conn, file_hash, None, "attachment"));
    assert!(insert_raw(conn, file_hash, None, "mail"));
    assert!(!insert_raw(conn, file_hash, None, "mail"));
    assert!(!insert_raw(conn, &[200; 32], None, "file"));
    assert!(!insert_raw(conn, &[201; 32], Some("a.pdf"), "fax"));
}
