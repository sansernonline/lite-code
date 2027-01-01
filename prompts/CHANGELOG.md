# Prompts

- 2026-12-26 · PR-BRAIN-INTENT-001 v1 (draft), from docs/PROMPT-LIBRARY.md 3.1. The input is the common
  envelope as JSON, not the `[user]` template.
- 2026-12-29 · PR-BRAIN-INTENT-001 v2 (draft), v1 retired. The answer is the intent alone, with `unsure` in
  place of `abstain`: a computer without a graphics card needs 5-7 s for the seven fields of v1 and about 1 s
  for one. The fixed part of the envelope comes before the message, and of a long message only the first 200
  and the last 100 characters are read.
- 2026-12-29 · PR-PLAN-DRAFT-001 v1 (draft): the planning round of "วางแผนก่อนทำ". It asks for five parts under
  fixed Thai headings, which `src/core/plan/plan.ts` reads; an answer without them is shown as an ordinary one.
- 2026-12-29 · PR-PLAN-RUN-001 v1 (draft): the round after "ดำเนินการต่อ". The plan itself goes along as the
  model's own message, never in this text. Both are sent as the system text and are not stored in the chat.
- 2026-12-30 · PR-MEM-SESSION-001 v1 (draft), from docs/PROMPT-LIBRARY.md 3.7, cut down for a small model: it
  only points at words of the user's message, as `goal`, `constraint`, `open_task` or `decision`. Code checks
  that the words are there, leaves out what is sensitive and finds the file paths itself. No operations on
  existing items: a new goal takes the place of Mini Brain's last one, and finished work stays until deleted.
- 2026-12-30 · PR-BRAIN-REWRITE-001 v1 (draft), from docs/PROMPT-LIBRARY.md 3.2, cut down for a small model: it
  says only whether a message is `unclear`, which known items it points at and what is missing from a closed
  list. The code writes the adjusted text, so no fact can come from the model. Two earlier drafts, never
  shipped: without `status` every clear question was flagged; copying the subject missed 3 of 7 unclear ones.
- 2026-12-30 · PR-BRAIN-ROUTE-001 v1 (draft), from docs/PROMPT-LIBRARY.md 3.3, cut down for a small model: it
  says only which stored fact holds the answer and how sure it is. The code quotes that fact, so nothing in the
  answer comes from the model, and compares the confidence with the user's threshold. It does not choose a model
  or a route. Questions that ask why, how, for advice or about now are not sent to it: a list of words in the code.
  The field for the confidence is called `sure` so that it comes last: the schema is sent with its fields in
  alphabetical order, and with `confidence` first the 3B model answered 10 of 30 questions instead of 27.
  Then the code checks that every naming word of the question stands in the fact: without it 3 of 20 unseen
  questions got the fact about something close ("cancel button" for "confirm button"), with it 0 of 20.
- 2026-12-31 · PR-BRAIN-RISK-001 v1 (draft), from docs/PROMPT-LIBRARY.md 3.8, cut down for a small model: it
  names one danger from a closed list, `none` or `unsure`. There is no word for safe or for a lower level, and no
  free text, which a command could write for it. The code raises the level by one step; `unsure`, a late or a
  malformed answer is the top level.
- 2027-01-01 · PR-BRAIN-CONTEXT-001 v1 (draft), from docs/PROMPT-LIBRARY.md 3.5, cut down for a small model: it
  only points at older turns the app has left out, by their number in the list, and cannot take one away. The
  code checks the numbers, how many there are and their size. Not measured with a real model yet, so it is off
  until the user turns it on.
