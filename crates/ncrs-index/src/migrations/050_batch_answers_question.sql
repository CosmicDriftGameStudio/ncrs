-- 1: the batch files the answer to a question about one document. It does not confirm a plan of
-- its folder, so it does not move the point from which the watcher counts files as new.
ALTER TABLE execution_batch ADD COLUMN answers_question INTEGER NOT NULL DEFAULT 0 CHECK (answers_question IN (0, 1));
