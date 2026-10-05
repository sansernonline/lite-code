-- DATA-DICTIONARY 4.4.2 · FR-CTX-15. Only the columns row 3 needs; later rows add theirs by migration.
CREATE TABLE conversations (
  id TEXT PRIMARY KEY,
  workspace_id TEXT NOT NULL REFERENCES workspaces (id) ON DELETE CASCADE,
  title TEXT NOT NULL DEFAULT 'บทสนทนาใหม่',
  created_at INTEGER NOT NULL,
  updated_at INTEGER NOT NULL,
  revision INTEGER NOT NULL DEFAULT 1
) STRICT;
