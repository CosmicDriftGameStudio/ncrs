//! The mail part of a rule: where the mail is moved to after it was filed,
//! whether that waits for the user's OK, and how often the user confirmed the
//! plan of the rule without changing it. Rules never delete mail.

use rusqlite::{params, Connection, OptionalExtension as _};

use crate::error::IndexError;
use crate::index::Index;
use crate::model::{corrupt, RuleId};

/// Unchanged OKs after which Hermes offers to let the rule run by itself.
pub const UNCHANGED_OKS_FOR_AUTOMATIC: u32 = 3;

const STAGE_WITH_OK: &str = "with_ok";
const STAGE_AUTOMATIC: &str = "automatic";

/// Whether a plan of the rule waits for the user's OK.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub enum RuleStage {
    #[default]
    WithOk,
    Automatic,
}

impl RuleStage {
    fn as_str(self) -> &'static str {
        match self {
            Self::WithOk => STAGE_WITH_OK,
            Self::Automatic => STAGE_AUTOMATIC,
        }
    }

    fn parse(text: &str) -> Result<Self, IndexError> {
        match text {
            STAGE_WITH_OK => Ok(Self::WithOk),
            STAGE_AUTOMATIC => Ok(Self::Automatic),
            other => Err(corrupt("rule_mail.stage", other)),
        }
    }
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct RuleMail {
    /// The folder of the mail account the mail is moved to; `None` leaves it.
    pub move_to_folder: Option<String>,
    pub stage: RuleStage,
    /// OKs in a row that left the plan of the rule as it was.
    pub unchanged_oks: u32,
}

fn require_rule(conn: &Connection, id: RuleId) -> Result<(), IndexError> {
    let found: Option<i64> = conn
        .query_row("SELECT id FROM rule WHERE id = ?1", [id.get()], |row| {
            row.get(0)
        })
        .optional()?;
    found.map(|_| ()).ok_or(IndexError::RuleNotFound(id))
}

impl Index {
    /// The defaults when the rule has no mail part yet.
    pub fn rule_mail(&self, id: RuleId) -> Result<RuleMail, IndexError> {
        let row: Option<(Option<String>, String, i64)> = self
            .connection()
            .query_row(
                "SELECT move_to_folder, stage, unchanged_oks FROM rule_mail WHERE rule_id = ?1",
                [id.get()],
                |row| Ok((row.get(0)?, row.get(1)?, row.get(2)?)),
            )
            .optional()?;
        let Some((move_to_folder, stage, unchanged)) = row else {
            return Ok(RuleMail::default());
        };
        Ok(RuleMail {
            move_to_folder,
            stage: RuleStage::parse(&stage)?,
            unchanged_oks: u32::try_from(unchanged)
                .map_err(|_negative| corrupt("rule_mail.unchanged_oks", &unchanged.to_string()))?,
        })
    }

    /// `None` or an empty name leaves the mail where it is.
    pub fn set_rule_mail_move_to(
        &self,
        id: RuleId,
        folder: Option<&str>,
    ) -> Result<(), IndexError> {
        require_rule(self.connection(), id)?;
        let named_folder = folder.map(str::trim).filter(|name| !name.is_empty());
        self.connection().execute(
            "INSERT INTO rule_mail (rule_id, move_to_folder) VALUES (?1, ?2)
             ON CONFLICT (rule_id) DO UPDATE SET move_to_folder = excluded.move_to_folder",
            params![id.get(), named_folder],
        )?;
        Ok(())
    }

    /// Back to `WithOk` starts the count of unchanged OKs anew.
    pub fn set_rule_stage(&self, id: RuleId, stage: RuleStage) -> Result<(), IndexError> {
        require_rule(self.connection(), id)?;
        self.connection().execute(
            "INSERT INTO rule_mail (rule_id, stage, automatic_since)
                 VALUES (?1, ?2, CASE ?2 WHEN ?3 THEN NULL ELSE CAST(strftime('%s', 'now') AS INTEGER) END)
             ON CONFLICT (rule_id) DO UPDATE SET stage = excluded.stage,
                 unchanged_oks = CASE excluded.stage WHEN ?3 THEN 0 ELSE unchanged_oks END,
                 automatic_since = CASE
                     WHEN excluded.stage = ?3 THEN NULL
                     WHEN stage = excluded.stage THEN automatic_since
                     ELSE excluded.automatic_since
                 END",
            params![id.get(), stage.as_str(), STAGE_WITH_OK],
        )?;
        Ok(())
    }

    /// When (unix seconds) the rule last switched to running by itself; `None` while it waits
    /// for OK, and for a rule that was automatic before this was kept.
    pub fn rule_automatic_since(&self, id: RuleId) -> Result<Option<i64>, IndexError> {
        let since: Option<Option<i64>> = self
            .connection()
            .query_row(
                "SELECT automatic_since FROM rule_mail WHERE rule_id = ?1",
                [id.get()],
                |row| row.get(0),
            )
            .optional()?;
        Ok(since.flatten())
    }

    /// Adds one to the OKs in a row that left the plan unchanged and returns
    /// the new count.
    pub fn count_unchanged_ok(&self, id: RuleId) -> Result<u32, IndexError> {
        require_rule(self.connection(), id)?;
        self.connection().execute(
            "INSERT INTO rule_mail (rule_id, unchanged_oks) VALUES (?1, 1)
             ON CONFLICT (rule_id) DO UPDATE SET unchanged_oks = unchanged_oks + 1",
            [id.get()],
        )?;
        Ok(self.rule_mail(id)?.unchanged_oks)
    }

    pub fn reset_unchanged_oks(&self, id: RuleId) -> Result<(), IndexError> {
        self.connection().execute(
            "UPDATE rule_mail SET unchanged_oks = 0 WHERE rule_id = ?1",
            [id.get()],
        )?;
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::model::{RuleOrigin, TargetId};
    use crate::test_support::{encrypted_index, rule_spec};

    fn index_with_rule() -> (tempfile::TempDir, Index, RuleId) {
        let (dir, mut index) = encrypted_index();
        let id = index
            .create_rule_in(&rule_spec(), RuleOrigin::Hand, &TargetId::main())
            .unwrap();
        (dir, index, id)
    }

    #[test]
    fn a_rule_remembers_when_it_switched_to_automatic() {
        let (_dir, index, id) = index_with_rule();
        assert_eq!(index.rule_automatic_since(id).unwrap(), None);
        index.set_rule_stage(id, RuleStage::Automatic).unwrap();
        let since = index.rule_automatic_since(id).unwrap().unwrap();
        assert!(since > 0);
        index.set_rule_stage(id, RuleStage::Automatic).unwrap();
        assert_eq!(index.rule_automatic_since(id).unwrap(), Some(since));
        index.set_rule_stage(id, RuleStage::WithOk).unwrap();
        assert_eq!(index.rule_automatic_since(id).unwrap(), None);
    }

    #[test]
    fn a_rule_without_a_mail_part_has_the_defaults() {
        let (_dir, index, id) = index_with_rule();
        let mail = index.rule_mail(id).unwrap();
        assert_eq!(mail, RuleMail::default());
        assert_eq!(mail.stage, RuleStage::WithOk);
        assert_eq!(mail.move_to_folder, None);
        assert_eq!(mail.unchanged_oks, 0);
    }

    #[test]
    fn the_folder_is_set_and_cleared_without_touching_the_rest() {
        let (_dir, index, id) = index_with_rule();
        index.set_rule_stage(id, RuleStage::Automatic).unwrap();
        index.set_rule_mail_move_to(id, Some(" Filed ")).unwrap();
        let mail = index.rule_mail(id).unwrap();
        assert_eq!(mail.move_to_folder.as_deref(), Some("Filed"));
        assert_eq!(mail.stage, RuleStage::Automatic);
        index.set_rule_mail_move_to(id, Some("  ")).unwrap();
        assert_eq!(index.rule_mail(id).unwrap().move_to_folder, None);
        index.set_rule_mail_move_to(id, None).unwrap();
        assert_eq!(index.rule_mail(id).unwrap().stage, RuleStage::Automatic);
    }

    #[test]
    fn back_to_with_ok_resets_the_count_and_automatic_keeps_it() {
        let (_dir, index, id) = index_with_rule();
        index.count_unchanged_ok(id).unwrap();
        index.count_unchanged_ok(id).unwrap();
        index.set_rule_stage(id, RuleStage::Automatic).unwrap();
        assert_eq!(index.rule_mail(id).unwrap().unchanged_oks, 2);
        index.set_rule_stage(id, RuleStage::WithOk).unwrap();
        let mail = index.rule_mail(id).unwrap();
        assert_eq!((mail.stage, mail.unchanged_oks), (RuleStage::WithOk, 0));
    }

    #[test]
    fn counting_an_ok_returns_the_new_count_and_a_reset_starts_over() {
        let (_dir, index, id) = index_with_rule();
        let counts: Vec<u32> = std::iter::repeat_with(|| index.count_unchanged_ok(id).unwrap())
            .take(3)
            .collect();
        assert_eq!(counts, [1, 2, 3]);
        index.reset_unchanged_oks(id).unwrap();
        assert_eq!(index.rule_mail(id).unwrap().unchanged_oks, 0);
        assert_eq!(index.count_unchanged_ok(id).unwrap(), 1);
    }

    #[test]
    fn editing_the_spec_of_the_rule_resets_the_count() {
        let (_dir, mut index, id) = index_with_rule();
        index.set_rule_mail_move_to(id, Some("Filed")).unwrap();
        index.count_unchanged_ok(id).unwrap();
        let mut spec = rule_spec();
        spec.filing_pattern = "{year}/{month}".to_owned();
        index.update_rule(id, &spec).unwrap();
        let mail = index.rule_mail(id).unwrap();
        assert_eq!(mail.unchanged_oks, 0);
        assert_eq!(mail.move_to_folder.as_deref(), Some("Filed"));
    }

    #[test]
    fn the_row_goes_with_the_rule() {
        let (_dir, index, id) = index_with_rule();
        index.set_rule_mail_move_to(id, Some("Filed")).unwrap();
        assert!(index.delete_rule(id).unwrap());
        let rows: i64 = index
            .connection()
            .query_row("SELECT count(*) FROM rule_mail", [], |row| row.get(0))
            .unwrap();
        assert_eq!(rows, 0);
    }

    #[test]
    fn a_rule_that_is_not_there_is_refused() {
        let (_dir, index, id) = index_with_rule();
        index.delete_rule(id).unwrap();
        assert!(matches!(
            index.set_rule_stage(id, RuleStage::Automatic),
            Err(IndexError::RuleNotFound(_))
        ));
        assert!(matches!(
            index.count_unchanged_ok(id),
            Err(IndexError::RuleNotFound(_))
        ));
    }
}
