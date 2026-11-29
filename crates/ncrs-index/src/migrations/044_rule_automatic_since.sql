-- When a rule of mail last switched to running by itself (unix seconds); NULL while the rule
-- waits for the user's OK, and for rules that were automatic before this was kept.

ALTER TABLE rule_mail ADD COLUMN automatic_since INTEGER;
