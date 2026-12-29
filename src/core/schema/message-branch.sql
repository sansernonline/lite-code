-- FR-CTX-13. An answer made again is a turn of its own, whose question stands beside the first one's in
-- the raw log. This says which questions belong together and which the user chose last; the messages
-- themselves never change. The first question may have no row: it is in the group anyway, chosen at 0.
CREATE TABLE message_branches (
  message_id TEXT PRIMARY KEY REFERENCES messages (id) ON DELETE CASCADE,
  -- The question of the first answer.
  branch_of TEXT NOT NULL REFERENCES messages (id) ON DELETE CASCADE,
  -- The branch with the highest one that has an answer is shown.
  chosen_seq INTEGER NOT NULL CHECK (chosen_seq >= 0)
) STRICT;

CREATE INDEX ix_message_branches_of ON message_branches (branch_of);
-- Whether a question is still being answered is asked of each branch.
CREATE INDEX ix_turns_question ON turns (user_message_id);
