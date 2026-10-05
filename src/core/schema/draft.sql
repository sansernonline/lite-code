-- Composer text not yet sent, autosaved for NFR-REL-01. Not yet in DATA-DICTIONARY (row 3 adds it).
CREATE TABLE drafts (
  conversation_id TEXT PRIMARY KEY REFERENCES conversations (id) ON DELETE CASCADE,
  text TEXT NOT NULL,
  updated_at INTEGER NOT NULL
) STRICT;
