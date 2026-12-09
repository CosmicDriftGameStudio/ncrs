-- How far back the folder was read, so a wider `since` later reads the older mails too.
ALTER TABLE mail_sync_state ADD COLUMN since_months INTEGER;
