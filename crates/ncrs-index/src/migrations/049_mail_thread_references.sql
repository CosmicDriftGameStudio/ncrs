-- The References chain of a mail, so a reply can carry it and land in the thread of the recipient.
-- NULL: not read yet (the mail was indexed before this step; the next sync reads the header).
-- '': the mail has no References header. Otherwise bare Message-IDs without angle brackets,
-- separated by one space, oldest first.
ALTER TABLE mail_header ADD COLUMN thread_references TEXT;
