-- DATA-DICTIONARY 4.4.5 and 4.4.6 (FR-CTX-09). The bytes are copied in here, encrypted with the
-- rest, so a later change of the file does not change the chat: a text in its chunks, an image in
-- data_base64. conversation_id is empty until the first question of a new chat takes the file.
-- is_local_only: its folder was local-only when it was attached or at a later check, whatever
-- becomes of the grant.
-- No embedding columns yet: retrieval is by keywords (OQ-D06), and an export cannot carry a BLOB.
CREATE TABLE attachments (
  id TEXT PRIMARY KEY,
  conversation_id TEXT REFERENCES conversations (id) ON DELETE CASCADE,
  message_id TEXT REFERENCES messages (id) ON DELETE CASCADE,
  kind TEXT NOT NULL CHECK (kind IN ('path', 'blob')),
  path TEXT NOT NULL,
  blob_sha256 TEXT,
  mime TEXT NOT NULL,
  size_bytes INTEGER NOT NULL CHECK (size_bytes >= 0),
  strategy TEXT NOT NULL DEFAULT 'full' CHECK (strategy IN ('full', 'retrieval')),
  token_estimate INTEGER NOT NULL CHECK (token_estimate >= 0),
  index_summary TEXT,
  created_at INTEGER NOT NULL,
  data_base64 TEXT,
  is_local_only INTEGER NOT NULL DEFAULT 0 CHECK (is_local_only IN (0, 1))
) STRICT;

CREATE INDEX attachments_by_conversation ON attachments (conversation_id);
CREATE INDEX attachments_by_message ON attachments (message_id);

CREATE TABLE attachment_chunks (
  id TEXT PRIMARY KEY,
  attachment_id TEXT NOT NULL REFERENCES attachments (id) ON DELETE CASCADE,
  seq INTEGER NOT NULL,
  text TEXT NOT NULL,
  tokens INTEGER NOT NULL CHECK (tokens >= 0),
  UNIQUE (attachment_id, seq)
) STRICT;
