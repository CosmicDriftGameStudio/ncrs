use super::super::*;
use super::keys::*;
use super::releases::*;
use crate::journal::{BatchKind, Transfer};
use rusqlite::Connection;

/// Steps before the mail move one: it is the 40th.
const STEPS_BEFORE_MAIL_MOVE: usize = 39;

fn count(conn: &Connection, from: &str) -> i64 {
    conn.query_row(&format!("SELECT count(*) FROM {from}"), [], |row| {
        row.get(0)
    })
    .unwrap()
}

#[test]
fn the_step_adds_two_empty_tables_and_leaves_the_batches_alone() {
    let (_dir, path, store) = copy_of_the_v1_7_0_index();
    let batches_before = {
        let index =
            Index::open_with_migrations(&path, &store, &MIGRATIONS[..STEPS_BEFORE_MAIL_MOVE])
                .unwrap();
        index.recent_batches(100).unwrap().len()
    };

    let index = Index::open_with_migrations(&path, &store, MIGRATIONS).unwrap();

    assert_eq!(user_version(&index), latest_version());
    assert_eq!(count(&index.conn, "mail_run"), 0);
    assert_eq!(count(&index.conn, "mail_move"), 0);
    assert_eq!(index.recent_batches(100).unwrap().len(), batches_before);
    let mut check = index.conn.prepare("PRAGMA foreign_key_check").unwrap();
    assert!(check.query([]).unwrap().next().unwrap().is_none());
}

#[test]
fn a_batch_of_an_old_index_takes_a_mail_run_mark_and_loses_it_with_the_batch() {
    let (_dir, path, store) = copy_of_the_v1_7_0_index();
    let index = Index::open_with_migrations(&path, &store, MIGRATIONS).unwrap();
    let batch = index
        .begin_named_batch(BatchKind::Hermes, "mail", Transfer::Copy)
        .unwrap();

    index.record_mail_run(batch, false).unwrap();
    assert_eq!(count(&index.conn, "mail_run"), 1);

    index
        .conn
        .execute("DELETE FROM execution_batch WHERE id = ?1", [batch.get()])
        .unwrap();
    assert_eq!(count(&index.conn, "mail_run"), 0);
}
