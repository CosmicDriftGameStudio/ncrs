//! Which rules fit the same attachment: the attachment then waits for the user.

use ncrs_index::RuleId;

use super::MailPlanRow;
use crate::sorting::plan_run::RowState;

/// Every pair `(rule, other)` of rules that two targets of one attachment came from, both ways round,
/// without repeats; a rule is paired with the rules its attachments clash with.
pub fn rules_on_the_same_mail(rows: &[MailPlanRow]) -> Vec<(RuleId, RuleId)> {
    let mut pairs: Vec<(RuleId, RuleId)> = Vec::new();
    for attachment in rows.iter().flat_map(|row| &row.attachments) {
        let RowState::Several(places) = &attachment.state else {
            continue;
        };
        for place in places {
            for other in places.iter().filter(|other| other.rule != place.rule) {
                let pair = (place.rule, other.rule);
                if !pairs.contains(&pair) {
                    pairs.push(pair);
                }
            }
        }
    }
    pairs
}

/// How many attachments of the plan wait on each rule, in the order the rules first appear.
pub fn attachments_per_rule(rows: &[MailPlanRow]) -> Vec<(RuleId, usize)> {
    let mut counts: Vec<(RuleId, usize)> = Vec::new();
    for attachment in rows.iter().flat_map(|row| &row.attachments) {
        let rules: Vec<RuleId> = match &attachment.state {
            RowState::Place(place) | RowState::NameTaken { place, .. } => vec![place.rule],
            RowState::Several(places) => places.iter().map(|place| place.rule).collect(),
            _ => continue,
        };
        for rule in rules {
            match counts.iter_mut().find(|(listed, _)| *listed == rule) {
                Some((_, count)) => *count += 1,
                None => counts.push((rule, 1)),
            }
        }
    }
    counts
}

#[cfg(test)]
mod tests {
    use std::path::PathBuf;

    use chrono::Utc;
    use ncrs_index::{
        ContentHash, DocumentFields, DocumentId, MailFacts, MailPlace, RuleMail, RuleStage,
        TargetId,
    };

    use super::*;
    use crate::sorting::mail_sorting::AttachmentRow;
    use crate::sorting::RowPlace;

    fn place(target: &str, rule: i64) -> RowPlace {
        RowPlace {
            target: TargetId::new(target).unwrap(),
            rule: RuleId::from_number(rule),
            relative: PathBuf::from("a.pdf"),
            fields: DocumentFields::default(),
        }
    }

    fn row(state: RowState) -> MailPlanRow {
        MailPlanRow {
            mail: DocumentId::from_number(1),
            place: MailPlace {
                account: "firma".to_owned(),
                folder: "INBOX".to_owned(),
                uidvalidity: 1,
                uid: 1,
            },
            facts: MailFacts {
                account: "firma".to_owned(),
                folder: "INBOX".to_owned(),
                from: String::new(),
                subject: String::new(),
                attachment_name: None,
            },
            sent_at: Some(Utc::now()),
            unread: false,
            answered: false,
            rule: None,
            rule_mail: RuleMail {
                move_to_folder: None,
                stage: RuleStage::WithOk,
                unchanged_oks: 0,
            },
            attachments: vec![AttachmentRow {
                document: DocumentId::from_number(2),
                part: "2".to_owned(),
                file_name: "a.pdf".to_owned(),
                hash: ContentHash([1; 32]),
                state,
            }],
        }
    }

    #[test]
    fn two_rules_that_fit_one_attachment_name_each_other() {
        let rows = [row(RowState::Several(vec![place("t1", 1), place("t2", 2)]))];

        assert_eq!(
            rules_on_the_same_mail(&rows),
            [
                (RuleId::from_number(1), RuleId::from_number(2)),
                (RuleId::from_number(2), RuleId::from_number(1)),
            ]
        );
    }

    #[test]
    fn attachments_wait_on_each_rule_that_fits_them() {
        let rows = [
            row(RowState::Place(place("t1", 1))),
            row(RowState::Several(vec![place("t1", 1), place("t2", 2)])),
            row(RowState::NoRule),
        ];

        assert_eq!(
            attachments_per_rule(&rows),
            [(RuleId::from_number(1), 2), (RuleId::from_number(2), 1)]
        );
    }

    #[test]
    fn an_attachment_with_one_place_clashes_with_nothing() {
        let rows = [row(RowState::Place(place("t1", 1)))];

        assert!(rules_on_the_same_mail(&rows).is_empty());
    }
}
