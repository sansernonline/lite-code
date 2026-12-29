-- DATA-DICTIONARY 4.4.17, 4.4.18 · FR-EASE-04. A revision is a row of its own. It names its turn where
-- the dictionary has `run_id`: there is no `runs` table yet.
CREATE UNIQUE INDEX ux_turns_id_conv ON turns (id, conversation_id);

CREATE TABLE plan_docs (
  id TEXT PRIMARY KEY,
  conversation_id TEXT NOT NULL REFERENCES conversations (id) ON DELETE CASCADE,
  -- The planning turn. The row is there from its start, with no body until the answer reads as a plan,
  -- so a turn asked again is still a planning turn after a restart.
  turn_id TEXT NOT NULL UNIQUE,
  -- The turn the approval started.
  run_turn_id TEXT,
  kind TEXT NOT NULL DEFAULT 'plan' CHECK (kind IN ('plan', 'tasks', 'summary')),
  rev INTEGER NOT NULL DEFAULT 1 CHECK (rev >= 1),
  status TEXT NOT NULL DEFAULT 'draft' CHECK (status IN ('draft', 'approved')),
  body_md TEXT NOT NULL DEFAULT '' CHECK (length(body_md) <= 200000),
  created_at INTEGER NOT NULL,
  CHECK ((status = 'approved') = (run_turn_id IS NOT NULL)),
  -- With the chat in the key, a plan cannot point at a turn of another chat, from a file either.
  FOREIGN KEY (turn_id, conversation_id) REFERENCES turns (id, conversation_id) ON DELETE CASCADE,
  FOREIGN KEY (run_turn_id, conversation_id) REFERENCES turns (id, conversation_id) ON DELETE CASCADE
) STRICT;

CREATE INDEX ix_plan_docs_conv ON plan_docs (conversation_id, created_at);

CREATE TABLE plan_comments (
  id TEXT PRIMARY KEY,
  plan_doc_id TEXT NOT NULL REFERENCES plan_docs (id) ON DELETE CASCADE,
  -- Of the plan the user was reading; an unsent comment moves on to the next revision.
  rev INTEGER NOT NULL CHECK (rev >= 1),
  quote TEXT NOT NULL CHECK (length(quote) BETWEEN 1 AND 2000),
  text TEXT NOT NULL CHECK (length(text) BETWEEN 1 AND 4000),
  sent_at INTEGER
) STRICT;

CREATE INDEX ix_plan_comments_doc ON plan_comments (plan_doc_id);
