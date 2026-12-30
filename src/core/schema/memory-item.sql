-- DATA-DICTIONARY memory_items · FR-MEM-01, 02, 03, 04, 06. One line of text that a person can read and
-- change; the shape is checked here too, because rows also come from files.
CREATE TABLE memory_items (
  id TEXT PRIMARY KEY,
  tier TEXT NOT NULL CHECK (tier IN ('session', 'project', 'user')),
  workspace_id TEXT REFERENCES workspaces (id) ON DELETE CASCADE,
  conversation_id TEXT REFERENCES conversations (id) ON DELETE CASCADE,
  category TEXT NOT NULL CHECK (category IN ('goal', 'constraint', 'pending_task', 'related_path', 'decision', 'other')),
  content_text TEXT NOT NULL CHECK (length(content_text) BETWEEN 1 AND 1000 AND content_text NOT GLOB '*[' || char(10, 13) || ']*'),
  author TEXT NOT NULL CHECK (author IN ('user', 'mini_brain')),
  -- The user told the app to keep something the filter would have left out.
  explicit_sensitive INTEGER NOT NULL DEFAULT 0 CHECK (explicit_sensitive IN (0, 1)),
  enabled INTEGER NOT NULL DEFAULT 1 CHECK (enabled IN (0, 1)),
  token_estimate INTEGER NOT NULL CHECK (token_estimate >= 0),
  -- Someone else may have written it, so a chat it is sent in holds outside content.
  is_from_file INTEGER NOT NULL DEFAULT 0 CHECK (is_from_file IN (0, 1)),
  last_used_at INTEGER,
  expires_at INTEGER,
  delete_suggested_at INTEGER,
  created_at INTEGER NOT NULL,
  updated_at INTEGER NOT NULL,
  revision INTEGER NOT NULL DEFAULT 1,
  CHECK (
    (tier = 'session' AND conversation_id IS NOT NULL AND workspace_id IS NULL)
    OR (tier = 'project' AND workspace_id IS NOT NULL AND conversation_id IS NULL)
    OR (tier = 'user' AND workspace_id IS NULL AND conversation_id IS NULL)
  )
) STRICT;

CREATE INDEX ix_memory_items_conv ON memory_items (conversation_id) WHERE conversation_id IS NOT NULL;
CREATE INDEX ix_memory_items_ws ON memory_items (workspace_id) WHERE workspace_id IS NOT NULL;

-- When Mini Brain took notes from the turn; NULL: not yet. What was said before this version is left alone.
ALTER TABLE turns ADD COLUMN memory_read_at INTEGER;
UPDATE turns SET memory_read_at = started_at;
