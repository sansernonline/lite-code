-- DATA-DICTIONARY 4.1.2, 4.4.2, 4.4.8, 4.4.9 · FR-BRAIN-02, 07, 10.
CREATE TABLE app_settings (
  key TEXT PRIMARY KEY,
  value_json TEXT NOT NULL CHECK (json_valid(value_json)),
  updated_at INTEGER NOT NULL,
  revision INTEGER NOT NULL DEFAULT 1
) STRICT;

-- NULL follows the app-wide setting.
ALTER TABLE conversations ADD COLUMN brain_enabled INTEGER CHECK (brain_enabled IN (0, 1));
ALTER TABLE turns ADD COLUMN direct_send INTEGER NOT NULL DEFAULT 0 CHECK (direct_send IN (0, 1));

-- A column whose function does not run yet stays NULL. `risk_suggested` is advice only (CON-09).
CREATE TABLE brain_decisions (
  turn_id TEXT PRIMARY KEY REFERENCES turns (id) ON DELETE CASCADE,
  intent TEXT,
  intent_confidence REAL CHECK (intent_confidence BETWEEN 0 AND 1),
  original_text TEXT NOT NULL,
  rewritten_text TEXT,
  rewrite_result TEXT NOT NULL DEFAULT 'none' CHECK (rewrite_result IN ('none', 'accepted', 'edited', 'rejected')),
  edited_text TEXT,
  route_chosen_json TEXT CHECK (json_valid(route_chosen_json)),
  skills_chosen_json TEXT CHECK (json_valid(skills_chosen_json)),
  dropped_context_json TEXT CHECK (json_valid(dropped_context_json)),
  risk_suggested INTEGER CHECK (risk_suggested BETWEEN 0 AND 3),
  duration_ms INTEGER CHECK (duration_ms >= 0),
  schema_valid INTEGER NOT NULL DEFAULT 1 CHECK (schema_valid IN (0, 1)),
  fallback TEXT NOT NULL DEFAULT 'none' CHECK (fallback IN ('none', 'timeout', 'schema_invalid', 'error')),
  answered_by_brain INTEGER NOT NULL DEFAULT 0 CHECK (answered_by_brain IN (0, 1)),
  est_saved_micros INTEGER CHECK (est_saved_micros >= 0),
  reason TEXT CHECK (reason IN ('no_connection', 'no_model', 'not_local', 'unreachable', 'http_status',
    'too_large', 'bad_body', 'off_schema', 'abstain', 'timeout', 'cancelled')),
  connection_id TEXT,
  model TEXT,
  -- The runtime was asked, and runs this model on this machine.
  is_on_device INTEGER NOT NULL DEFAULT 0 CHECK (is_on_device IN (0, 1)),
  prompt_versions_json TEXT NOT NULL CHECK (json_valid(prompt_versions_json))
) STRICT;
