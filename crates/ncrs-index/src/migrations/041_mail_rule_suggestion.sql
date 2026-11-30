-- What the user decided about the rules Hermes suggests from past mail: per
-- account and sender, whether a suggestion became a rule ('taken'), was turned
-- down ('dismissed') or is never to be offered again ('never'). A taken
-- suggestion points at its rule; with the rule gone the sender may be
-- suggested again. `sender` is the lower-cased address.

CREATE TABLE mail_rule_suggestion (
    account TEXT NOT NULL,
    sender TEXT NOT NULL,
    name TEXT NOT NULL,
    state TEXT NOT NULL CHECK (state IN ('taken', 'dismissed', 'never')),
    rule_id INTEGER REFERENCES rule (id) ON DELETE CASCADE,
    decided_at INTEGER NOT NULL,
    PRIMARY KEY (account, sender)
);
