-- DATA-DICTIONARY 4.6.1 · folder grants (FR-FS-01, 02, 10, 13). A list kept on this machine only:
-- an export does not carry it.
CREATE TABLE grants (
  id TEXT PRIMARY KEY,
  workspace_id TEXT NOT NULL REFERENCES workspaces (id) ON DELETE CASCADE,
  path TEXT NOT NULL,
  is_dir INTEGER NOT NULL DEFAULT 1 CHECK (is_dir IN (0, 1)),
  level TEXT NOT NULL DEFAULT 'read_only' CHECK (level IN ('read_only', 'read_write_ask', 'read_write_noask')),
  expiry_kind TEXT NOT NULL DEFAULT 'conversation' CHECK (expiry_kind IN ('conversation', 'one_hour', 'twenty_four_hours', 'until_revoked')),
  expires_at INTEGER CHECK (expires_at IS NOT NULL OR expiry_kind NOT IN ('one_hour', 'twenty_four_hours')),
  conversation_id TEXT REFERENCES conversations (id) ON DELETE CASCADE CHECK (conversation_id IS NOT NULL OR expiry_kind <> 'conversation'),
  local_only INTEGER NOT NULL DEFAULT 0 CHECK (local_only IN (0, 1)),
  confirm_writes INTEGER NOT NULL DEFAULT 1 CHECK (confirm_writes IN (0, 1)),
  revoked_at INTEGER,
  created_at INTEGER NOT NULL,
  updated_at INTEGER NOT NULL,
  revision INTEGER NOT NULL DEFAULT 1
) STRICT;

CREATE UNIQUE INDEX ix_grants_active ON grants (workspace_id, path) WHERE revoked_at IS NULL;
CREATE INDEX ix_grants_expiry ON grants (expires_at) WHERE expires_at IS NOT NULL;
