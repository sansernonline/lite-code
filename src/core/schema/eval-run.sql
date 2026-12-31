-- FR-BRAIN-14, FR-CTX-19. A run of an evaluation set; the words of its questions and answers are not kept.
CREATE TABLE eval_runs (
  id TEXT PRIMARY KEY,
  suite TEXT NOT NULL CHECK (suite IN ('brain', 'context')),
  dataset_version TEXT NOT NULL,
  case_count INTEGER NOT NULL CHECK (case_count BETWEEN 1 AND 1000),
  route_label TEXT NOT NULL,
  model_label TEXT NOT NULL,
  started_at INTEGER NOT NULL,
  -- NULL: it did not get to the last question, for whatever reason, or is still running.
  finished_at INTEGER
) STRICT;

-- `base` is what `tested` is compared with: sent raw against Mini Brain, everything against the selection.
CREATE TABLE eval_answers (
  run_id TEXT NOT NULL REFERENCES eval_runs (id) ON DELETE CASCADE,
  case_id TEXT NOT NULL,
  side TEXT NOT NULL CHECK (side IN ('base', 'tested')),
  -- The share of the reference facts found; NULL: the question failed, which is not a wrong answer.
  score REAL CHECK (score BETWEEN 0 AND 1),
  error_code TEXT,
  tokens_in INTEGER NOT NULL CHECK (tokens_in >= 0),
  tokens_out INTEGER NOT NULL CHECK (tokens_out >= 0),
  -- NULL: the price was unknown.
  cost_usd_micros INTEGER CHECK (cost_usd_micros >= 0),
  total_ms INTEGER NOT NULL CHECK (total_ms >= 0),
  -- Mini Brain looked at this question. It does not always: it can be too slow or not there.
  is_brain_used INTEGER NOT NULL DEFAULT 0 CHECK (is_brain_used IN (0, 1)),
  PRIMARY KEY (run_id, case_id, side),
  CHECK ((score IS NULL) = (error_code IS NOT NULL))
) STRICT;
