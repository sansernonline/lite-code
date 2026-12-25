-- DATA-DICTIONARY 4.6.10 · FR-TOOL-06, 07. Only the columns row 14 needs. `allow_this_run` lives in
-- memory only. Not part of the export: an approval does not travel to another machine.
CREATE TABLE tool_policies (
  tool_key TEXT PRIMARY KEY,
  approval_policy TEXT NOT NULL DEFAULT 'ask_every' CHECK (approval_policy IN ('ask_every', 'allow_always')),
  updated_at INTEGER NOT NULL
) STRICT;
