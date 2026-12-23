//! What the Accounts page says about the learning of one mail account: since when Hermes reads
//! its mail for rules and what became of the suggestions.

use chrono::{DateTime, Utc};
use rusqlite::params;

use crate::error::IndexError;
use crate::index::Index;
use crate::model::timestamp_from_column;
use crate::rows::Rows as _;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct MailLearningStats {
    pub account: String,
    pub since: DateTime<Utc>,
    /// Every suggestion made so far: decided ones and those still waiting.
    pub proposals: u32,
    /// Suggestions that became a rule.
    pub taken: u32,
    /// Of the taken ones, the rules that wait for the user's OK.
    pub with_ok: u32,
    /// Of the taken ones, the rules that run by themselves.
    pub automatic: u32,
    /// Suggestions nobody decided on yet.
    pub fresh: u32,
}

fn count_of(value: i64) -> u32 {
    u32::try_from(value).unwrap_or(0)
}

impl Index {
    /// A look at the mail of `account` found `fresh` undecided suggestions. The first look
    /// marks the day learning began.
    pub fn note_mail_learning(
        &self,
        account: &str,
        fresh: u32,
        now: DateTime<Utc>,
    ) -> Result<(), IndexError> {
        self.connection().execute(
            "INSERT INTO mail_learning (account, since, fresh) VALUES (?1, ?2, ?3)
             ON CONFLICT (account) DO UPDATE SET fresh = excluded.fresh",
            params![account, now.timestamp(), fresh],
        )?;
        Ok(())
    }

    /// One entry per account Hermes looked at, by account name.
    pub fn mail_learning_stats(&self) -> Result<Vec<MailLearningStats>, IndexError> {
        self.connection().list(
            "SELECT l.account, l.since, l.fresh,
                (SELECT COUNT(*) FROM mail_rule_suggestion s WHERE s.account = l.account),
                (SELECT COUNT(*) FROM mail_rule_suggestion s
                    WHERE s.account = l.account AND s.state = 'taken'),
                (SELECT COUNT(*) FROM mail_rule_suggestion s
                    JOIN rule_mail m ON m.rule_id = s.rule_id
                    WHERE s.account = l.account AND s.state = 'taken' AND m.stage = 'with_ok'),
                (SELECT COUNT(*) FROM mail_rule_suggestion s
                    JOIN rule_mail m ON m.rule_id = s.rule_id
                    WHERE s.account = l.account AND s.state = 'taken' AND m.stage = 'automatic')
             FROM mail_learning l ORDER BY l.account",
            [],
            |row| {
                let count = |index: usize| row.get::<_, i64>(index);
                Ok::<_, IndexError>(MailLearningStats {
                    account: row.get(0)?,
                    since: timestamp_from_column("mail_learning.since", row.get(1)?)?,
                    proposals: count_of(count(3)? + count(2)?),
                    taken: count_of(count(4)?),
                    with_ok: count_of(count(5)?),
                    automatic: count_of(count(6)?),
                    fresh: count_of(count(2)?),
                })
            },
        )
    }
}

#[cfg(test)]
mod tests {
    use chrono::TimeZone as _;

    use super::*;
    use crate::mail_suggestion::{MailSuggestionKey, MailSuggestionState};
    use crate::test_support::plain_index;

    fn key(sender: &str) -> MailSuggestionKey {
        MailSuggestionKey {
            account: "work".to_owned(),
            sender: sender.to_owned(),
        }
    }

    #[test]
    fn the_first_look_sets_the_day_and_every_look_the_waiting_count() {
        let (_dir, index) = plain_index();
        let first = Utc.with_ymd_and_hms(2026, 10, 2, 8, 0, 0).unwrap();
        let later = Utc.with_ymd_and_hms(2026, 11, 20, 8, 0, 0).unwrap();
        index.note_mail_learning("work", 4, first).unwrap();
        index.note_mail_learning("work", 2, later).unwrap();
        index
            .set_mail_suggestion_state(
                &key("a@x.example"),
                "A",
                MailSuggestionState::Dismissed,
                None,
            )
            .unwrap();

        let stats = index.mail_learning_stats().unwrap();

        assert_eq!(stats.len(), 1);
        assert_eq!(stats[0].since, first);
        assert_eq!(
            (stats[0].fresh, stats[0].proposals, stats[0].taken),
            (2, 3, 0)
        );
    }

    #[test]
    fn an_account_nobody_looked_at_has_no_entry() {
        assert!(plain_index().1.mail_learning_stats().unwrap().is_empty());
    }
}
