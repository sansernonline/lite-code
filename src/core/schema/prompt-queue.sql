-- DATA-DICTIONARY 4.12.1-4.12.2 · FR-QUEUE-01..03. No routes, agent_defs, devices or users table
-- exists yet, so those ids are plain text; `model_choice_id` is the picker's "connection\nmodel".
CREATE TABLE prompt_queue (
  id TEXT PRIMARY KEY,
  owner_kind TEXT NOT NULL CHECK (owner_kind IN ('chat', 'run')),
  owner_id TEXT NOT NULL,
  position INTEGER NOT NULL,
  text TEXT NOT NULL CHECK (length(text) > 0 AND length(text) <= 100000),
  attachments TEXT NOT NULL DEFAULT '[]' CHECK (json_valid(attachments)),
  model_choice_id TEXT NOT NULL,
  model_label TEXT NOT NULL,
  is_local INTEGER NOT NULL CHECK (is_local IN (0, 1)),
  -- "ส่งดิบ" pressed for this message.
  is_raw INTEGER NOT NULL DEFAULT 0 CHECK (is_raw IN (0, 1)),
  agent_id TEXT,
  caution_level TEXT NOT NULL CHECK (caution_level IN ('ask_always', 'balanced', 'allowed_folders')),
  mode TEXT NOT NULL DEFAULT 'chat' CHECK (mode IN ('chat', 'agent', 'loop')),
  permission TEXT NOT NULL DEFAULT 'ask' CHECK (permission IN ('ask', 'auto', 'system')),
  status TEXT NOT NULL DEFAULT 'queued' CHECK (status IN ('queued', 'sending', 'done', 'cancelled')),
  turn_id TEXT REFERENCES turns (id) ON DELETE SET NULL,
  est_cost_usd_micros INTEGER CHECK (est_cost_usd_micros >= 0),
  created_at INTEGER NOT NULL,
  created_by_device_id TEXT,
  created_by_user_id TEXT,
  updated_at INTEGER NOT NULL,
  revision INTEGER NOT NULL DEFAULT 1
) STRICT;

CREATE UNIQUE INDEX ux_prompt_queue_position ON prompt_queue (owner_kind, owner_id, position)
  WHERE status = 'queued';
CREATE INDEX ix_prompt_queue_turn ON prompt_queue (turn_id);

CREATE TABLE queue_state (
  owner_kind TEXT NOT NULL CHECK (owner_kind IN ('chat', 'run')),
  owner_id TEXT NOT NULL,
  paused INTEGER NOT NULL DEFAULT 0 CHECK (paused IN (0, 1)),
  pause_reason TEXT CHECK (pause_reason IN ('user', 'turn_failed', 'user_stopped', 'emergency_stop',
    'budget_cap', 'route_unavailable', 'app_restarted', 'send_interrupted', 'permission_changed',
    'needs_compaction', 'not_sent', 'imported')),
  updated_at INTEGER NOT NULL,
  PRIMARY KEY (owner_kind, owner_id)
) STRICT;

-- `owner_id` points at two tables, so no foreign key deletes these.
CREATE TRIGGER queue_chat_deleted AFTER DELETE ON conversations
BEGIN
  DELETE FROM prompt_queue WHERE owner_kind = 'chat' AND owner_id = OLD.id;
  DELETE FROM queue_state WHERE owner_kind = 'chat' AND owner_id = OLD.id;
END;

-- FR-QUEUE-02, 04: in the same write that ends a turn, its item is done and, unless the turn ended
-- well, the chat's queue is held. A stop may arrive after the turn already reads as failed.
CREATE TRIGGER queue_turn_ended AFTER UPDATE OF status ON turns
WHEN NEW.status <> 'running' AND NEW.status <> OLD.status
BEGIN
  UPDATE prompt_queue SET status = 'done' WHERE turn_id = NEW.id AND status = 'sending';
  INSERT INTO queue_state (owner_kind, owner_id, paused, pause_reason, updated_at)
    SELECT 'chat', NEW.conversation_id, 1,
      CASE NEW.status WHEN 'cancelled' THEN 'user_stopped' ELSE 'turn_failed' END,
      coalesce(NEW.ended_at, NEW.started_at)
    WHERE NEW.status <> 'done' AND EXISTS (SELECT 1 FROM prompt_queue
      WHERE owner_kind = 'chat' AND owner_id = NEW.conversation_id AND status = 'queued')
    ON CONFLICT (owner_kind, owner_id) DO UPDATE
      SET paused = 1, pause_reason = excluded.pause_reason, updated_at = excluded.updated_at
      WHERE queue_state.paused = 0
        OR (queue_state.pause_reason = 'turn_failed' AND excluded.pause_reason = 'user_stopped');
END;
