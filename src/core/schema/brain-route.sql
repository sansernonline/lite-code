-- DATA-DICTIONARY brain_decisions · FR-BRAIN-13. `answered_by_brain` = 1: the answer is a fact from memory, and
-- no other model was asked. `route_min` is what the user had set when it was decided.
ALTER TABLE brain_decisions ADD COLUMN route_reason TEXT CHECK (route_reason IN ('no_connection', 'no_model',
  'not_local', 'unreachable', 'http_status', 'too_large', 'bad_body', 'off_schema', 'timeout', 'cancelled'));
ALTER TABLE brain_decisions ADD COLUMN route_ms INTEGER CHECK (route_ms >= 0);
ALTER TABLE brain_decisions ADD COLUMN route_confidence REAL CHECK (route_confidence BETWEEN 0 AND 1);
ALTER TABLE brain_decisions ADD COLUMN route_min REAL CHECK (route_min BETWEEN 0 AND 1);
ALTER TABLE brain_decisions ADD COLUMN route_tokens INTEGER CHECK (route_tokens >= 0);
