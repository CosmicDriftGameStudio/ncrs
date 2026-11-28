use super::super::*;
use super::keys::*;
use super::releases::*;
use crate::rule_mail::RuleMail;
use rusqlite::Connection;

/// Steps before the rule mail one: it is the 39th.
const STEPS_BEFORE_RULE_MAIL: usize = 38;

fn count(conn: &Connection, from: &str) -> i64 {
    conn.query_row(&format!("SELECT count(*) FROM {from}"), [], |row| {
        row.get(0)
    })
    .unwrap()
}

#[test]
fn the_step_adds_an_empty_table_and_leaves_every_rule_with_the_defaults() {
    let (_dir, path, store) = copy_of_the_v1_7_0_index();
    let rules_before = {
        let index =
            Index::open_with_migrations(&path, &store, &MIGRATIONS[..STEPS_BEFORE_RULE_MAIL])
                .unwrap();
        index.rules().unwrap()
    };
    assert!(!rules_before.is_empty());

    let index = Index::open_with_migrations(&path, &store, MIGRATIONS).unwrap();

    assert_eq!(user_version(&index), latest_version());
    assert_eq!(count(&index.conn, "rule_mail"), 0);
    assert_eq!(index.rules().unwrap(), rules_before);
    for rule in &rules_before {
        assert_eq!(index.rule_mail(rule.id).unwrap(), RuleMail::default());
    }
    let mut check = index.conn.prepare("PRAGMA foreign_key_check").unwrap();
    assert!(check.query([]).unwrap().next().unwrap().is_none());
}

#[test]
fn a_rule_of_an_old_index_takes_a_mail_part_and_loses_it_with_the_rule() {
    let (_dir, path, store) = copy_of_the_v1_7_0_index();
    let index = Index::open_with_migrations(&path, &store, MIGRATIONS).unwrap();
    let id = index.rules().unwrap().first().unwrap().id;

    index.set_rule_mail_move_to(id, Some("Filed")).unwrap();
    assert_eq!(count(&index.conn, "rule_mail"), 1);

    assert!(index.delete_rule(id).unwrap());
    assert_eq!(count(&index.conn, "rule_mail"), 0);
}
