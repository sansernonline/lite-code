-- NFR-REL-01. Calls that began to run and whose result is not stored yet, so that after a crash
-- "not run" is never said of work that may have happened. Of this machine only.
CREATE TABLE started_calls (
  conversation_id TEXT NOT NULL REFERENCES conversations (id) ON DELETE CASCADE,
  call_id TEXT NOT NULL,
  PRIMARY KEY (conversation_id, call_id)
) STRICT;
