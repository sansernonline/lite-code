-- DATA-DICTIONARY 4.1.3 · created with row 3 because every conversation needs one (4.4.2 workspace_id NOT NULL).
CREATE TABLE workspaces (
  id TEXT PRIMARY KEY,
  name TEXT NOT NULL UNIQUE,
  root_path TEXT,
  local_only INTEGER NOT NULL DEFAULT 0 CHECK (local_only IN (0, 1)),
  project_memory_enabled INTEGER NOT NULL DEFAULT 1 CHECK (project_memory_enabled IN (0, 1)),
  is_vcs_repo INTEGER NOT NULL DEFAULT 0 CHECK (is_vcs_repo IN (0, 1)),
  last_opened_at INTEGER,
  created_at INTEGER NOT NULL,
  updated_at INTEGER NOT NULL,
  revision INTEGER NOT NULL DEFAULT 1
) STRICT;

CREATE INDEX ix_workspaces_recent ON workspaces (last_opened_at DESC);
