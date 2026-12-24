//! The question "may this rule run by itself from now on?", asked when a rule
//! of mail was confirmed often enough without a change. Questions wait in
//! line; the first one is on screen.

use std::collections::VecDeque;

use ncrs_index::RuleId;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct AutomaticAsk {
    pub rule: RuleId,
    /// OKs in a row that left the plan as it was.
    pub oks: u32,
}

#[derive(Debug, Default)]
pub struct AutomaticQueue {
    waiting: VecDeque<AutomaticAsk>,
}

impl AutomaticQueue {
    /// A rule already waiting is not asked twice.
    pub fn push(&mut self, ask: AutomaticAsk) {
        if !self.waiting.iter().any(|waiting| waiting.rule == ask.rule) {
            self.waiting.push_back(ask);
        }
    }

    pub fn current(&self) -> Option<&AutomaticAsk> {
        self.waiting.front()
    }

    /// The answer was given: the next question comes up.
    pub fn take_current(&mut self) -> Option<AutomaticAsk> {
        self.waiting.pop_front()
    }

    /// The rule was answered elsewhere; the others keep waiting.
    pub fn answered(&mut self, rule: RuleId) {
        self.waiting.retain(|ask| ask.rule != rule);
    }

    pub fn is_asking(&self) -> bool {
        !self.waiting.is_empty()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::rules_page::fixtures::rule_id;

    #[test]
    fn questions_come_one_after_another_and_a_rule_is_asked_once() {
        let mut queue = AutomaticQueue::default();
        assert!(!queue.is_asking());
        queue.push(AutomaticAsk {
            rule: rule_id(1),
            oks: 3,
        });
        queue.push(AutomaticAsk {
            rule: rule_id(2),
            oks: 4,
        });
        queue.push(AutomaticAsk {
            rule: rule_id(1),
            oks: 5,
        });
        assert_eq!(queue.current().map(|ask| ask.rule), Some(rule_id(1)));
        assert_eq!(queue.take_current().map(|ask| ask.oks), Some(3));
        assert_eq!(queue.current().map(|ask| ask.rule), Some(rule_id(2)));
        queue.take_current();
        assert!(!queue.is_asking());
    }

    #[test]
    fn an_answer_given_elsewhere_takes_only_its_own_rule_out() {
        let mut queue = AutomaticQueue::default();
        for number in [1, 2] {
            queue.push(AutomaticAsk {
                rule: rule_id(number),
                oks: 3,
            });
        }
        queue.answered(rule_id(2));
        assert_eq!(queue.current().map(|ask| ask.rule), Some(rule_id(1)));
        queue.answered(rule_id(1));
        assert!(!queue.is_asking());
    }

    #[test]
    fn escape_answers_not_now_and_the_next_question_comes_up() {
        let mut hermes = crate::Hermes::default();
        for number in [1, 2] {
            hermes.automatic.push(AutomaticAsk {
                rule: rule_id(number),
                oks: 3,
            });
        }
        assert!(crate::dialog_is_open(&hermes));

        assert!(crate::close_dialog(&mut hermes).is_some());

        assert_eq!(
            hermes.automatic.current().map(|ask| ask.rule),
            Some(rule_id(2))
        );
    }
}
