-- D151 · FR-EXEC-12. Core's own note that a chat has read content from outside. Only ever set to 1,
-- and not carried by an export: an import sets it for every chat it brings.
ALTER TABLE conversations ADD COLUMN has_outside_content INTEGER NOT NULL DEFAULT 0 CHECK (has_outside_content IN (0, 1));

UPDATE conversations SET has_outside_content = 1
WHERE id IN (SELECT conversation_id FROM messages WHERE role = 'tool' OR origin NOT IN ('user', 'model'));
