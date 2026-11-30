-- A mail and the text of an attachment are documents of their own origin.
-- The same bytes may be a file, an attachment and, with another mail, a second
-- attachment, so the hash is unique per origin and not alone. The ids stay,
-- because the full text table is keyed by them.

CREATE TABLE document_new (
    id INTEGER PRIMARY KEY AUTOINCREMENT,
    hash BLOB NOT NULL CHECK (length(hash) = 32),
    path TEXT,
    source TEXT NOT NULL,
    received_at INTEGER NOT NULL,
    status TEXT NOT NULL,
    sender_id INTEGER REFERENCES sender (id),
    kind_id INTEGER REFERENCES document_kind (id),
    document_date TEXT,
    document_number TEXT,
    amount_minor INTEGER,
    currency TEXT,
    file_size INTEGER,
    file_mtime INTEGER,
    missing_since INTEGER,
    recipient TEXT,
    fields_read_version INTEGER NOT NULL DEFAULT 0,
    ai_asked INTEGER NOT NULL DEFAULT 0,
    origin_kind TEXT NOT NULL DEFAULT 'file' CHECK (origin_kind IN ('file', 'mail', 'attachment')),
    has_text INTEGER NOT NULL DEFAULT 0 CHECK (has_text IN (0, 1)),
    UNIQUE (hash, origin_kind),
    CHECK ((amount_minor IS NULL) = (currency IS NULL)),
    CHECK (origin_kind <> 'file' OR path IS NOT NULL)
);

INSERT INTO document_new (id, hash, path, source, received_at, status, sender_id, kind_id,
    document_date, document_number, amount_minor, currency, file_size, file_mtime, missing_since,
    recipient, fields_read_version, ai_asked, origin_kind, has_text)
SELECT id, hash, path, source, received_at, status, sender_id, kind_id,
    document_date, document_number, amount_minor, currency, file_size, file_mtime, missing_since,
    recipient, fields_read_version, ai_asked, origin_kind, has_text
FROM document;

-- The copy only knows max(id). Carrying the old counter over keeps the id of a
-- deleted newest document from being given out again (see 027).
DELETE FROM sqlite_sequence WHERE name = 'document_new';
UPDATE sqlite_sequence SET name = 'document_new' WHERE name = 'document';

DROP TABLE document;
ALTER TABLE document_new RENAME TO document;

CREATE INDEX document_by_path ON document (path);

CREATE TRIGGER document_text_follows_document AFTER DELETE ON document
BEGIN
    DELETE FROM document_text WHERE rowid = OLD.id;
END;

-- `gone_since` and not `missing_since`: a mail deleted on the server keeps its
-- header and text and stays findable, a missing file does not.
CREATE TABLE mail_header (
    document_id INTEGER PRIMARY KEY REFERENCES document (id) ON DELETE CASCADE,
    account TEXT NOT NULL,
    message_id TEXT,
    sender TEXT NOT NULL,
    recipients TEXT NOT NULL,
    subject TEXT NOT NULL,
    sent_at INTEGER,
    flags TEXT NOT NULL,
    gone_since INTEGER
);

CREATE INDEX mail_header_by_message_id ON mail_header (account, message_id);

CREATE TABLE mail_location (
    document_id INTEGER NOT NULL REFERENCES document (id) ON DELETE CASCADE,
    account TEXT NOT NULL,
    folder TEXT NOT NULL,
    uidvalidity INTEGER NOT NULL,
    uid INTEGER NOT NULL,
    PRIMARY KEY (account, folder, uidvalidity, uid)
);

CREATE INDEX mail_location_by_document ON mail_location (document_id);

CREATE TABLE mail_attachment (
    mail_document_id INTEGER NOT NULL REFERENCES document (id) ON DELETE CASCADE,
    part TEXT NOT NULL,
    attachment_document_id INTEGER NOT NULL REFERENCES document (id) ON DELETE CASCADE,
    file_name TEXT NOT NULL,
    PRIMARY KEY (mail_document_id, part)
);

CREATE INDEX mail_attachment_by_attachment ON mail_attachment (attachment_document_id);

CREATE TABLE mail_sync_state (
    account TEXT NOT NULL,
    folder TEXT NOT NULL,
    uidvalidity INTEGER NOT NULL,
    last_uid INTEGER NOT NULL,
    modseq INTEGER,
    PRIMARY KEY (account, folder)
);
