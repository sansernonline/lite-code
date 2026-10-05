-- DATA-DICTIONARY 4.4.12 · working context (FR-CTX-15) = the items of the latest turn; rebuilt from the raw log.
CREATE TABLE context_items (
  id TEXT PRIMARY KEY,
  turn_id TEXT NOT NULL REFERENCES turns (id) ON DELETE CASCADE,
  item_type TEXT NOT NULL CHECK (item_type IN ('message', 'turn_summary', 'memory', 'skill', 'tool_schema', 'attachment', 'reasoning', 'system')),
  ref_id TEXT,
  category TEXT NOT NULL CHECK (category IN ('system_preset', 'long_term_memory', 'memory_items', 'skill_instructions', 'tool_schemas', 'attachments', 'reasoning_trace', 'history')),
  tokens INTEGER NOT NULL DEFAULT 0 CHECK (tokens >= 0),
  included INTEGER NOT NULL CHECK (included IN (0, 1)),
  exclusion_reason TEXT,
  user_restored INTEGER NOT NULL DEFAULT 0 CHECK (user_restored IN (0, 1)),
  position INTEGER NOT NULL DEFAULT 0
) STRICT;

CREATE INDEX ix_context_items_turn ON context_items (turn_id, included, position);
