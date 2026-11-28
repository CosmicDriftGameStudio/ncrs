-- A file that went out by mail: who got it and when, for the file panel's
-- "Per Mail gesendet an …". Keyed by the file's document, so a moved file keeps it.
CREATE TABLE sent_by_mail (
    document_id INTEGER PRIMARY KEY REFERENCES document (id) ON DELETE CASCADE,
    recipient TEXT NOT NULL,
    sent_at INTEGER NOT NULL
);
