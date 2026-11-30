-- What a rule does with a mail it files: where the mail goes afterwards, whether
-- that waits for the user's OK or runs by itself, and how many OKs in a row left
-- the plan unchanged. A rule without a row has the defaults. Rules never delete mail.

CREATE TABLE rule_mail (
    rule_id INTEGER PRIMARY KEY REFERENCES rule (id) ON DELETE CASCADE,
    move_to_folder TEXT,
    stage TEXT NOT NULL DEFAULT 'with_ok' CHECK (stage IN ('with_ok', 'automatic')),
    unchanged_oks INTEGER NOT NULL DEFAULT 0 CHECK (unchanged_oks >= 0)
);
