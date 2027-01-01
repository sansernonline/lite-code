-- DATA-DICTIONARY brain_decisions · FR-BRAIN-03, FR-CTX-17. Older turns the app had left out and Mini Brain
-- named; `context_ms` NULL: there was nothing to ask about. The turns themselves are in `context_items`.
ALTER TABLE brain_decisions ADD COLUMN context_reason TEXT CHECK (context_reason IN ('no_connection', 'no_model',
  'not_local', 'unreachable', 'http_status', 'too_large', 'bad_body', 'off_schema', 'timeout', 'no_time',
  'over_budget', 'paused', 'switched_off', 'cancelled'));
ALTER TABLE brain_decisions ADD COLUMN context_ms INTEGER CHECK (context_ms >= 0);
ALTER TABLE brain_decisions ADD COLUMN context_count INTEGER CHECK (context_count BETWEEN 0 AND 3);
