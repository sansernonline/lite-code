-- FR-CTX-03, FR-CTX-04. A summary that was sent in the place of a chat's oldest messages, for a model
-- whose window has no room for them. The messages themselves are never touched, so a model with room
-- gets them again.
CREATE TABLE context_compactions (
  id TEXT PRIMARY KEY,
  conversation_id TEXT NOT NULL REFERENCES conversations (id) ON DELETE CASCADE,
  trigger TEXT NOT NULL CHECK (trigger IN ('auto_window', 'user')),
  -- {"throughMessageId", "messageCount"}: that message and everything before it in its branch.
  covers_json TEXT NOT NULL CHECK (json_valid(covers_json)),
  summary_text TEXT NOT NULL,
  tokens_before INTEGER NOT NULL CHECK (tokens_before >= 0),
  tokens_after INTEGER NOT NULL CHECK (tokens_after >= 0),
  confirmed_by_user INTEGER NOT NULL DEFAULT 0 CHECK (confirmed_by_user IN (0, 1)),
  reverted_at INTEGER,
  created_at INTEGER NOT NULL
) STRICT;

CREATE INDEX ix_context_compactions_conv ON context_compactions (conversation_id, created_at);

-- The summary a turn was sent with; NULL: every message went as it is.
ALTER TABLE turns ADD COLUMN compaction_id TEXT REFERENCES context_compactions (id) ON DELETE SET NULL;
