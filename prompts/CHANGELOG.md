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
