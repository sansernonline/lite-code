-- DATA-DICTIONARY 4.4.16 · FR-TOOL-11: skills and tools switched on or off per conversation.
CREATE TABLE thread_toggles (
  conversation_id TEXT NOT NULL REFERENCES conversations (id) ON DELETE CASCADE,
  kind TEXT NOT NULL CHECK (kind IN ('skill', 'tool')),
  ref TEXT NOT NULL,
  enabled INTEGER NOT NULL CHECK (enabled IN (0, 1)),
  PRIMARY KEY (conversation_id, kind, ref)
) STRICT;
