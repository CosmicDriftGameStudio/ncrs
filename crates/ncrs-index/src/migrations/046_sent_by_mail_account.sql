-- The mail account a file went out with (`MailAccount.id`), for the footer's "· Privat". Empty
-- for files sent before this column existed.
ALTER TABLE sent_by_mail ADD COLUMN account TEXT;
