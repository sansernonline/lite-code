-- DATA-DICTIONARY 4.4.3 · raw log (FR-CTX-15, FR-CTX-20): rows are never changed once final.
CREATE TABLE messages (
  id TEXT PRIMARY KEY,
  conversation_id TEXT NOT NULL REFERENCES conversations (id) ON DELETE CASCADE,
  parent_id TEXT REFERENCES messages (id) ON DELETE CASCADE,
  role TEXT NOT NULL CHECK (role IN ('user', 'assistant', 'system', 'tool', 'marker')),
  origin TEXT NOT NULL CHECK (origin IN ('user', 'model', 'tool_result', 'file_content', 'web_content', 'mcp_result', 'external_agent', 'mini_brain', 'hook')),
  content_json TEXT NOT NULL CHECK (json_valid(content_json)),
  status TEXT NOT NULL DEFAULT 'complete' CHECK (status IN ('streaming', 'partial', 'complete', 'error')),
  created_at INTEGER NOT NULL
) STRICT;

CREATE INDEX ix_messages_conv_time ON messages (conversation_id, created_at);

-- INSERT OR REPLACE / REPLACE / upsert on an existing id would overwrite it without an UPDATE.
CREATE TRIGGER messages_append_only_insert BEFORE INSERT ON messages
WHEN EXISTS (SELECT 1 FROM messages WHERE id = NEW.id)
BEGIN
  SELECT RAISE(ABORT, 'raw_log_append_only');
END;

-- Only a row still streaming may change, and only its content and status (NFR-REL-01 saves it in steps);
-- identity and provenance (origin, CON-11) never change.
CREATE TRIGGER messages_append_only_update BEFORE UPDATE ON messages
WHEN OLD.status <> 'streaming'
  OR NEW.id IS NOT OLD.id
  OR NEW.conversation_id IS NOT OLD.conversation_id
  OR NEW.parent_id IS NOT OLD.parent_id
  OR NEW.role IS NOT OLD.role
  OR NEW.origin IS NOT OLD.origin
  OR NEW.created_at IS NOT OLD.created_at
BEGIN
  SELECT RAISE(ABORT, 'raw_log_append_only');
END;

-- A message goes only with its conversation (user deletes their data, FR-DATA-01).
CREATE TRIGGER messages_append_only_delete BEFORE DELETE ON messages
WHEN EXISTS (SELECT 1 FROM conversations WHERE id = OLD.conversation_id)
BEGIN
  SELECT RAISE(ABORT, 'raw_log_append_only');
END;
