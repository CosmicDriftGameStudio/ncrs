use rusqlite::Connection;

use crate::error::IndexError;

/// Schema steps, applied in order. Append-only: a step is never edited once a
/// release has shipped it, and a release that adds steps adds a fixture built
/// with it (`tests/fixtures`).
pub const MIGRATIONS: &[&str] = &[
    include_str!("migrations/001_documents.sql"),
    include_str!("migrations/002_locations.sql"),
    include_str!("migrations/003_location_profile.sql"),
    include_str!("migrations/004_rule_evidence.sql"),
    include_str!("migrations/005_discarded_rule_suggestions.sql"),
    include_str!("migrations/006_reorganisation_plan.sql"),
    include_str!("migrations/007_execution_journal.sql"),
    include_str!("migrations/008_saved_queries.sql"),
    include_str!("migrations/009_excluded_path.sql"),
    include_str!("migrations/010_field_origin.sql"),
    include_str!("migrations/011_rule_conditions.sql"),
    include_str!("migrations/012_sender_alias.sql"),
    include_str!("migrations/013_rule_order.sql"),
    include_str!("migrations/014_rule_suggestion_kind.sql"),
    include_str!("migrations/015_sender_alias_per_sender.sql"),
    include_str!("migrations/016_tax_context.sql"),
    include_str!("migrations/017_tax_context_conditions.sql"),
    include_str!("migrations/018_rule_origin.sql"),
    include_str!("migrations/019_saved_query_sender.sql"),
    include_str!("migrations/020_tags_instead_of_tax_contexts.sql"),
    include_str!("migrations/021_file_list_tag.sql"),
    include_str!("migrations/022_fields_read_version.sql"),
    include_str!("migrations/023_named_runs.sql"),
    include_str!("migrations/024_ai_asked.sql"),
    include_str!("migrations/025_rule_origin_chat.sql"),
    include_str!("migrations/026_document_origin.sql"),
    include_str!("migrations/027_document_ids_not_reused.sql"),
    include_str!("migrations/028_plain_windows_paths.sql"),
    include_str!("migrations/029_rule_and_review_ids_not_reused.sql"),
    include_str!("migrations/030_file_list_tag_per_group.sql"),
    include_str!("migrations/031_document_has_text.sql"),
    include_str!("migrations/032_field_origin_detected.sql"),
    include_str!("migrations/033_excluded_path_automatic.sql"),
    include_str!("migrations/034_filed_inbox_path.sql"),
    include_str!("migrations/035_duplicate_path_in_archive.sql"),
    include_str!("migrations/036_resolve_reviews_of_filed_documents.sql"),
    include_str!("migrations/037_targets_and_backlog.sql"),
    include_str!("migrations/038_mail_origin.sql"),
    include_str!("migrations/039_rule_mail.sql"),
    include_str!("migrations/040_mail_move.sql"),
    include_str!("migrations/041_mail_rule_suggestion.sql"),
    include_str!("migrations/042_sent_by_mail.sql"),
    include_str!("migrations/043_mail_synced_at.sql"),
    include_str!("migrations/044_rule_automatic_since.sql"),
    include_str!("migrations/045_mail_server_folder.sql"),
    include_str!("migrations/046_sent_by_mail_account.sql"),
    include_str!("migrations/047_mail_learning.sql"),
    include_str!("migrations/048_mail_sync_since.sql"),
    include_str!("migrations/049_mail_thread_references.sql"),
    include_str!("migrations/050_batch_answers_question.sql"),
    include_str!("migrations/051_execution_item_rule.sql"),
];

/// All pending steps run in one transaction together with the bump of
/// `user_version`, so a failing step leaves the file at its old version with
/// its old content. The error names the version found and the failing step.
///
/// Foreign keys are off while steps run and switched on afterwards, also when
/// a step fails: a step that rebuilds a table drops it, and with enforcement on
/// that drop would fire `ON DELETE CASCADE` and silently delete the rows that
/// reference it. The bundled SQLite defaults to on, so it is switched off
/// explicitly. The pragma is a no-op inside a transaction, so it stays outside.
pub fn run_migrations(conn: &mut Connection, steps: &[&str]) -> Result<(), IndexError> {
    conn.pragma_update(None, "foreign_keys", false)?;
    let applied: u32 = conn.pragma_query_value(None, "user_version", |row| row.get(0))?;
    let supported = u32::try_from(steps.len()).unwrap_or(u32::MAX);
    let migrated = if applied > supported {
        Err(IndexError::SchemaTooNew {
            found: applied,
            supported,
        })
    } else {
        apply_pending_steps(conn, steps, applied, supported)
    };
    conn.pragma_update(None, "foreign_keys", true)?;
    migrated
}

fn apply_pending_steps(
    conn: &mut Connection,
    steps: &[&str],
    applied: u32,
    supported: u32,
) -> Result<(), IndexError> {
    if applied == supported {
        return Ok(());
    }
    let failed_at = |step: u32, reason: String| IndexError::MigrationFailed {
        from: applied,
        step,
        reason,
    };
    let tx = conn.transaction()?;
    for (index, sql) in steps.iter().enumerate().skip(applied as usize) {
        let step = u32::try_from(index + 1).unwrap_or(u32::MAX);
        tx.execute_batch(sql)
            .map_err(|error| failed_at(step, error.to_string()))?;
        let violated = tx
            .prepare("PRAGMA foreign_key_check")
            .and_then(|mut check| check.exists([]))
            .map_err(|error| failed_at(step, error.to_string()))?;
        if violated {
            return Err(failed_at(step, "a foreign key check failed".to_owned()));
        }
    }
    tx.pragma_update(None, "user_version", supported)?;
    tx.commit()?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn table_exists(conn: &Connection, name: &str) -> bool {
        conn.query_row(
            "SELECT count(*) FROM sqlite_master WHERE name = ?1",
            [name],
            |row| row.get::<_, i64>(0),
        )
        .unwrap()
            == 1
    }

    fn version(conn: &Connection) -> u32 {
        conn.pragma_query_value(None, "user_version", |row| row.get(0))
            .unwrap()
    }

    #[test]
    fn a_failing_second_pending_step_undoes_the_first() {
        let mut conn = Connection::open_in_memory().unwrap();

        let err = run_migrations(
            &mut conn,
            &[
                "CREATE TABLE first (id INTEGER);",
                "CREATE TABLE first (id INTEGER);",
            ],
        )
        .unwrap_err();

        assert!(
            matches!(
                err,
                IndexError::MigrationFailed {
                    from: 0,
                    step: 2,
                    ..
                }
            ),
            "{err}"
        );
        assert!(!table_exists(&conn, "first"));
        assert_eq!(version(&conn), 0);
    }

    #[test]
    fn foreign_keys_stay_enforced_after_a_failed_or_refused_migration() {
        let foreign_keys = |conn: &Connection| -> i64 {
            conn.pragma_query_value(None, "foreign_keys", |row| row.get(0))
                .unwrap()
        };
        let mut failing = Connection::open_in_memory().unwrap();
        run_migrations(&mut failing, &["CREATE TABLE t (id INTEGER);", "NOT SQL;"]).unwrap_err();
        assert_eq!(foreign_keys(&failing), 1);

        let mut too_new = Connection::open_in_memory().unwrap();
        run_migrations(&mut too_new, &["CREATE TABLE t (id INTEGER);"]).unwrap();
        run_migrations(&mut too_new, &[]).unwrap_err();
        assert_eq!(foreign_keys(&too_new), 1);
    }

    #[test]
    fn pending_steps_apply_together_and_set_the_version_once() {
        let mut conn = Connection::open_in_memory().unwrap();

        run_migrations(
            &mut conn,
            &[
                "CREATE TABLE a (id INTEGER);",
                "CREATE TABLE b (id INTEGER);",
            ],
        )
        .unwrap();

        assert!(table_exists(&conn, "a") && table_exists(&conn, "b"));
        assert_eq!(version(&conn), 2);
    }

    /// The steps that come before `step`, found by its content, so a step inserted earlier cannot
    /// shift what a test means to apply first.
    fn steps_before(step: &str) -> &'static [&'static str] {
        let at = MIGRATIONS
            .iter()
            .position(|known| *known == step)
            .expect("the step is one of MIGRATIONS");
        &MIGRATIONS[..at]
    }

    #[test]
    fn batches_written_before_named_runs_keep_their_items_and_read_as_moves() {
        let mut conn = Connection::open_in_memory().unwrap();
        let (_, before) = MIGRATIONS.split_last().unwrap();
        run_migrations(&mut conn, before).unwrap();
        conn.execute_batch(
            "INSERT INTO execution_batch (kind, started_at, finished_at) VALUES ('filing', 5, 6);
             INSERT INTO execution_item (batch_id, seq, from_path, to_path, hash, duplicate, state)
             VALUES (1, 0, '/a', '/b', x'00', 0, 'moved');",
        )
        .unwrap();

        run_migrations(&mut conn, MIGRATIONS).unwrap();

        let (kind, name, transfer, finished): (String, Option<String>, String, Option<i64>) = conn
            .query_row(
                "SELECT kind, name, transfer, finished_at FROM execution_batch WHERE id = 1",
                [],
                |row| Ok((row.get(0)?, row.get(1)?, row.get(2)?, row.get(3)?)),
            )
            .unwrap();
        assert_eq!(
            (kind.as_str(), name, transfer.as_str(), finished),
            ("filing", None, "move", Some(6))
        );
        let items: i64 = conn
            .query_row("SELECT count(*) FROM execution_item", [], |row| row.get(0))
            .unwrap();
        assert_eq!(items, 1);
        conn.execute(
            "INSERT INTO execution_batch (kind, started_at, transfer) VALUES ('hermes', 7, 'trash')",
            [],
        )
        .unwrap();
    }

    #[test]
    fn reviews_of_documents_filed_before_are_resolved_and_the_others_stay_open() {
        let mut conn = Connection::open_in_memory().unwrap();
        let before = steps_before(include_str!(
            "migrations/036_resolve_reviews_of_filed_documents.sql"
        ));
        run_migrations(&mut conn, before).unwrap();
        conn.execute_batch(
            "INSERT INTO document (id, hash, path, source, received_at, status)
             VALUES (1, zeroblob(32), '/a', 'inbox', 1, 'filed'),
                    (2, x'0101010101010101010101010101010101010101010101010101010101010101', '/b', 'inbox', 1, 'in_review');
             INSERT INTO review_entry (document_id, reason, created_at)
             VALUES (1, 'no_matching_rule', 5), (2, 'no_matching_rule', 5);",
        )
        .unwrap();

        let with_resolved_reviews =
            steps_before(include_str!("migrations/037_targets_and_backlog.sql"));
        run_migrations(&mut conn, with_resolved_reviews).unwrap();

        let open: Vec<i64> = conn
            .prepare("SELECT document_id FROM review_entry WHERE resolved_at IS NULL")
            .unwrap()
            .query_map([], |row| row.get(0))
            .unwrap()
            .collect::<Result<_, _>>()
            .unwrap();
        assert_eq!(open, [2]);
    }

    #[test]
    fn the_sent_by_mail_table_comes_with_the_last_step() {
        let mut conn = Connection::open_in_memory().unwrap();
        let before = steps_before(include_str!("migrations/042_sent_by_mail.sql"));
        run_migrations(&mut conn, before).unwrap();
        assert!(!table_exists(&conn, "sent_by_mail"));

        run_migrations(&mut conn, MIGRATIONS).unwrap();

        assert!(table_exists(&conn, "sent_by_mail"));
        assert_eq!(version(&conn) as usize, MIGRATIONS.len());
    }

    #[test]
    fn a_mail_indexed_before_the_references_step_reads_null() {
        let mut conn = Connection::open_in_memory().unwrap();
        let before = steps_before(include_str!("migrations/049_mail_thread_references.sql"));
        run_migrations(&mut conn, before).unwrap();
        conn.execute_batch(
            "INSERT INTO document (id, hash, path, source, received_at, status, origin_kind)
             VALUES (1, zeroblob(32), NULL, 'mail', 0, 'new', 'mail');
             INSERT INTO mail_header (document_id, account, sender, recipients, subject, flags)
             VALUES (1, 'a', 's', 'r', 'subject', '');",
        )
        .unwrap();

        run_migrations(&mut conn, MIGRATIONS).unwrap();

        let chain: Option<String> = conn
            .query_row(
                "SELECT thread_references FROM mail_header WHERE document_id = 1",
                [],
                |row| row.get(0),
            )
            .unwrap();
        assert_eq!(chain, None);
    }

    #[test]
    fn a_batch_recorded_before_the_answer_step_answers_no_question() {
        let mut conn = Connection::open_in_memory().unwrap();
        let before = steps_before(include_str!("migrations/050_batch_answers_question.sql"));
        run_migrations(&mut conn, before).unwrap();
        conn.execute_batch("INSERT INTO execution_batch (kind, started_at) VALUES ('hermes', 5);")
            .unwrap();

        run_migrations(&mut conn, MIGRATIONS).unwrap();

        let answers: i64 = conn
            .query_row("SELECT answers_question FROM execution_batch", [], |row| {
                row.get(0)
            })
            .unwrap();
        assert_eq!(answers, 0);
    }

    #[test]
    fn an_item_journaled_before_the_rule_step_names_no_rule() {
        let mut conn = Connection::open_in_memory().unwrap();
        let before = steps_before(include_str!("migrations/051_execution_item_rule.sql"));
        run_migrations(&mut conn, before).unwrap();
        conn.execute_batch(
            "INSERT INTO execution_batch (id, kind, started_at) VALUES (1, 'hermes', 5);
             INSERT INTO execution_item
                 (batch_id, seq, from_path, to_path, hash, duplicate, state)
             VALUES (1, 0, '/a', '/b', zeroblob(32), 0, 'moved');",
        )
        .unwrap();

        run_migrations(&mut conn, MIGRATIONS).unwrap();

        let rule: Option<i64> = conn
            .query_row("SELECT rule_id FROM execution_item", [], |row| row.get(0))
            .unwrap();
        assert_eq!(rule, None);
    }
}
