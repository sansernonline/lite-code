-- DATA-DICTIONARY 4.2.1. Only the columns row 12b needs. No key: it stays in the keychain (NFR-SEC-01).
CREATE TABLE connections (
  id TEXT PRIMARY KEY,
  name TEXT NOT NULL UNIQUE,
  dialect TEXT NOT NULL CHECK (dialect IN ('anthropic', 'google', 'openai_compat')),
  base_url TEXT NOT NULL,
  preset_id TEXT,
  data_route TEXT NOT NULL CHECK (data_route IN ('direct', 'third_party', 'on_device')),
  status TEXT NOT NULL DEFAULT 'unreachable'
    CHECK (status IN ('ready', 'bad_credentials', 'quota_low', 'unreachable')),
  -- NULL means the add never finished: the record and its key are removed at the next start.
  status_checked_at INTEGER,
  created_at INTEGER NOT NULL
) STRICT;
