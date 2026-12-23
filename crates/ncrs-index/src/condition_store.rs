use rusqlite::{params, Connection};

use crate::error::IndexError;
use crate::model::{parse_condition_kind, Condition, ConditionKind};
use crate::regex_limits::compile_bounded_regex;
use crate::rows::Rows as _;

pub fn require_compilable_regexes(list: &[Condition]) -> Result<(), IndexError> {
    for (position, condition) in list.iter().enumerate() {
        if condition.kind != ConditionKind::Regex {
            continue;
        }
        if let Err(err) = compile_bounded_regex(&condition.value) {
            return Err(IndexError::InvalidRegex {
                position,
                reason: err.to_string(),
            });
        }
    }
    Ok(())
}

pub fn replace_conditions(
    conn: &Connection,
    id: i64,
    list: &[Condition],
) -> Result<(), IndexError> {
    conn.execute("DELETE FROM rule_condition WHERE rule_id = ?1", [id])?;
    for (position, condition) in list.iter().enumerate() {
        conn.execute(
            "INSERT INTO rule_condition (rule_id, position, kind, value, negated)
             VALUES (?1, ?2, ?3, ?4, ?5)",
            params![
                id,
                i64::try_from(position).unwrap_or(i64::MAX),
                condition.kind.as_str(),
                condition.value,
                condition.negated,
            ],
        )?;
    }
    Ok(())
}

pub fn read_conditions(conn: &Connection, id: i64) -> Result<Vec<Condition>, IndexError> {
    conn.list(
        "SELECT kind, value, negated FROM rule_condition WHERE rule_id = ?1 ORDER BY position",
        [id],
        |row| {
            let kind: String = row.get(0)?;
            Ok::<_, IndexError>(Condition {
                kind: parse_condition_kind(&kind)?,
                value: row.get(1)?,
                negated: row.get(2)?,
            })
        },
    )
}
