-- What filing a mail leaves behind besides files: whether the run that did it
-- ran by itself, and the mails it moved to another folder of their account,
-- so taking the run back can move them again. Rules never delete mail.

CREATE TABLE mail_run (
    batch_id INTEGER PRIMARY KEY REFERENCES execution_batch (id) ON DELETE CASCADE,
    automatic INTEGER NOT NULL CHECK (automatic IN (0, 1))
);

-- `batch_id` is the first batch of the run. The place after the move is only
-- known when the server told it.
CREATE TABLE mail_move (
    id INTEGER PRIMARY KEY AUTOINCREMENT,
    batch_id INTEGER NOT NULL REFERENCES execution_batch (id) ON DELETE CASCADE,
    mail_document_id INTEGER NOT NULL REFERENCES document (id) ON DELETE CASCADE,
    account TEXT NOT NULL,
    from_folder TEXT NOT NULL,
    to_folder TEXT NOT NULL,
    to_uidvalidity INTEGER,
    to_uid INTEGER,
    moved_back_at INTEGER,
    CHECK ((to_uidvalidity IS NULL) = (to_uid IS NULL))
);

CREATE INDEX mail_move_by_batch ON mail_move (batch_id);
