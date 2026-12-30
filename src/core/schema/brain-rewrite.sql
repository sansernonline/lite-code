-- DATA-DICTIONARY brain_decisions, conversations · FR-BRAIN-05, 06. `rewritten_text` is what was offered;
-- it goes to the model only when `rewrite_result` says that the user took it.
ALTER TABLE brain_decisions ADD COLUMN rewrite_reason TEXT CHECK (rewrite_reason IN ('no_connection', 'no_model',
  'not_local', 'unreachable', 'http_status', 'too_large', 'bad_body', 'off_schema', 'timeout', 'cancelled'));
ALTER TABLE brain_decisions ADD COLUMN rewrite_ms INTEGER CHECK (rewrite_ms >= 0);
-- "ไม่ต้องถามอีก ใช้ที่ปรับให้เสมอ" of this chat.
ALTER TABLE conversations ADD COLUMN rewrite_auto INTEGER NOT NULL DEFAULT 0 CHECK (rewrite_auto IN (0, 1));
