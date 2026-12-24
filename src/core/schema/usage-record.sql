-- DATA-DICTIONARY 4.9.1 · FR-OBS-01, 07. Only the columns that have a source today.
-- The three ids are plain text, not foreign keys: ON DELETE SET NULL is an UPDATE, and a cost record
-- is never updated. The id of a deleted conversation says nothing about it.
CREATE TABLE usage_records (
  id TEXT PRIMARY KEY,
  kind TEXT NOT NULL CHECK (kind IN ('chat', 'brain', 'probe', 'compare', 'agent_step', 'external_agent', 'summary')),
  conversation_id TEXT,
  turn_id TEXT,
  message_id TEXT,
  route_id TEXT,
  -- Snapshot of the connection's name, so the route stays readable after the connection is removed.
  route_label TEXT NOT NULL,
  model_label TEXT NOT NULL,
  tokens_in INTEGER CHECK (tokens_in >= 0),
  tokens_out INTEGER CHECK (tokens_out >= 0),
  estimated INTEGER NOT NULL DEFAULT 0 CHECK (estimated IN (0, 1)),
  -- NULL means the price or the tokens were unknown; it is never counted as free.
  cost_usd_micros INTEGER CHECK (cost_usd_micros >= 0),
  ttft_ms INTEGER CHECK (ttft_ms >= 0),
  total_ms INTEGER CHECK (total_ms >= 0),
  status TEXT NOT NULL DEFAULT 'ok' CHECK (status IN ('ok', 'error', 'cancelled')),
  error_code TEXT,
  created_at INTEGER NOT NULL
) STRICT;

CREATE INDEX ix_usage_time ON usage_records (created_at);
CREATE INDEX ix_usage_conv ON usage_records (conversation_id);
CREATE INDEX ix_usage_turn ON usage_records (turn_id);

CREATE TRIGGER usage_records_append_only_insert BEFORE INSERT ON usage_records
WHEN EXISTS (SELECT 1 FROM usage_records WHERE id = NEW.id)
BEGIN
  SELECT RAISE(ABORT, 'usage_append_only');
END;

CREATE TRIGGER usage_records_append_only_update BEFORE UPDATE ON usage_records
BEGIN
  SELECT RAISE(ABORT, 'usage_append_only');
END;

CREATE TRIGGER usage_records_append_only_delete BEFORE DELETE ON usage_records
BEGIN
  SELECT RAISE(ABORT, 'usage_append_only');
END;
