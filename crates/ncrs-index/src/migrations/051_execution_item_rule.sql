-- 1: the rule that gave a moved or copied file its place, so that rule's count includes what runs
-- filed. The index serves ON DELETE SET NULL, which otherwise scans the whole journal per deleted rule.
ALTER TABLE execution_item ADD COLUMN rule_id INTEGER REFERENCES rule (id) ON DELETE SET NULL;
CREATE INDEX execution_item_rule ON execution_item (rule_id);
