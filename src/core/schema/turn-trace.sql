-- FR-OBS-06 · DATA-DICTIONARY 4.4.8, 4.4.11, 4.4.14. The rule is kept as its text: there is no routing_rules table yet.
ALTER TABLE turns ADD COLUMN routing_rule TEXT;
-- One destination per line.
ALTER TABLE turns ADD COLUMN destination_summary TEXT;
ALTER TABLE turns ADD COLUMN error_code TEXT;

CREATE TABLE context_ledger_entries (
  id TEXT PRIMARY KEY,
  turn_id TEXT NOT NULL REFERENCES turns (id) ON DELETE CASCADE,
  category TEXT NOT NULL CHECK (category IN ('system_preset', 'long_term_memory', 'memory_items', 'skill_instructions', 'tool_schemas', 'attachments', 'reasoning_trace', 'history')),
  tokens INTEGER NOT NULL CHECK (tokens >= 0),
  item_count INTEGER NOT NULL DEFAULT 0 CHECK (item_count >= 0),
  UNIQUE (turn_id, category)
) STRICT;

-- Counts and kinds only: there is no column a masked value could go into.
CREATE TABLE redaction_events (
  id TEXT PRIMARY KEY,
  turn_id TEXT NOT NULL REFERENCES turns (id) ON DELETE CASCADE,
  kind TEXT NOT NULL CHECK (kind IN ('api_key', 'email', 'thai_national_id', 'other')),
  count INTEGER NOT NULL CHECK (count >= 1),
  created_at INTEGER NOT NULL
) STRICT;

CREATE INDEX ix_redaction_turn ON redaction_events (turn_id);
