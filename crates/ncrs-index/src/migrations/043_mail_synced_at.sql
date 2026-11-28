-- When the sync of the folder last ended well; unset until the next sync after this change.
ALTER TABLE mail_sync_state ADD COLUMN synced_at INTEGER;
