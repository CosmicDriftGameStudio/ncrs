//! Which watched mail sources are being filed right now, and what is still due
//! afterwards. Pure bookkeeping: the runs are started by `update::mail_runs`.

use std::collections::BTreeSet;

/// An account (its id) and a folder of it.
pub type MailKey = (String, String);

#[derive(Debug, Default)]
pub struct MailWatching {
    running: BTreeSet<MailKey>,
    /// A change came while the source ran: one more run follows.
    again: BTreeSet<MailKey>,
    /// A problem is told once, not at every retry.
    told: BTreeSet<MailKey>,
}

/// What a finished run leaves to do.
#[derive(Debug, Default, PartialEq, Eq)]
pub struct MailSettled {
    /// Changes came meanwhile: run once more.
    pub run_again: bool,
    /// The problem, when it was not told already.
    pub error: Option<String>,
}

impl MailWatching {
    /// The run may start now. A source that runs already is marked to run once
    /// more when it is done.
    pub fn begin(&mut self, key: &MailKey) -> bool {
        if self.running.contains(key) {
            self.again.insert(key.clone());
            return false;
        }
        self.running.insert(key.clone());
        true
    }

    pub fn is_running(&self, key: &MailKey) -> bool {
        self.running.contains(key)
    }

    pub fn finish(&mut self, key: &MailKey, result: &Result<usize, String>) -> MailSettled {
        self.running.remove(key);
        let run_again = self.again.remove(key);
        let error = match result {
            Ok(_) => {
                self.told.remove(key);
                None
            }
            Err(detail) => self.told.insert(key.clone()).then(|| detail.clone()),
        };
        MailSettled { run_again, error }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn key() -> MailKey {
        ("work".to_owned(), "INBOX".to_owned())
    }

    #[test]
    fn a_change_during_a_run_makes_exactly_one_more_run() {
        let mut watching = MailWatching::default();
        assert!(watching.begin(&key()));
        assert!(!watching.begin(&key()));
        assert!(!watching.begin(&key()));

        let settled = watching.finish(&key(), &Ok(2));

        assert!(settled.run_again);
        assert!(watching.begin(&key()));
        assert!(!watching.finish(&key(), &Ok(0)).run_again);
    }

    #[test]
    fn an_error_is_told_once_until_a_run_goes_through() {
        let mut watching = MailWatching::default();
        let failed = Err("no connection".to_owned());
        watching.begin(&key());
        assert_eq!(
            watching.finish(&key(), &failed).error.as_deref(),
            Some("no connection")
        );
        watching.begin(&key());
        assert_eq!(watching.finish(&key(), &failed).error, None);
        watching.begin(&key());
        watching.finish(&key(), &Ok(1));
        watching.begin(&key());
        assert!(watching.finish(&key(), &failed).error.is_some());
    }
}
