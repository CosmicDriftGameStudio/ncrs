-- When Hermes first learned rules from the mail of an account (unix seconds) and how many
-- suggestions the last look found that nobody decided on yet. The decisions themselves are in
-- mail_rule_suggestion.

CREATE TABLE mail_learning (
    account TEXT PRIMARY KEY,
    since INTEGER NOT NULL,
    fresh INTEGER NOT NULL DEFAULT 0 CHECK (fresh >= 0)
);
