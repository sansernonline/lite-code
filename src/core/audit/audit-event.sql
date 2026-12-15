-- DATA-DICTIONARY 4.6.4 · audit log (FR-EXEC-15, BR-EXEC-060): append-only, and chained with HMAC under a
-- key held only in the OS keychain, so an edit by someone who has the file but not the keychain is detected.
-- Someone who can read the keychain can re-chain it (threat model: src-tauri/src/store/audit_log.rs).
-- Only data_wipe_all (D69) removes it, by deleting the whole database file.
CREATE TABLE audit_events (
  seq INTEGER PRIMARY KEY AUTOINCREMENT,
  ts INTEGER NOT NULL,
  category TEXT NOT NULL CHECK (category IN ('command', 'file_access', 'approval_disabled', 'policy_change', 'sandbox_disabled', 'grant_change', 'protected_path_block', 'emergency_stop', 'backup', 'device_paired', 'device_revoked', 'login', 'login_failed', 'remote_access_change', 'unattended_auto_reject', 'other')),
  actor_type TEXT NOT NULL CHECK (actor_type IN ('user', 'agent', 'skill', 'hook', 'mcp', 'external_agent', 'system')),
  actor_ref TEXT,
  action TEXT NOT NULL,
  target TEXT,
  result TEXT NOT NULL CHECK (result IN ('ok', 'denied', 'rejected', 'error')),
  command_request_id TEXT,
  device_id TEXT,
  user_id TEXT,
  details_json TEXT CHECK (details_json IS NULL OR json_valid(details_json)),
  prev_hash TEXT,
  hash TEXT NOT NULL
) STRICT;

CREATE INDEX ix_audit_ts ON audit_events (ts);
CREATE INDEX ix_audit_actor ON audit_events (actor_type, actor_ref, ts);
CREATE INDEX ix_audit_target ON audit_events (category, target);
CREATE INDEX ix_audit_device ON audit_events (device_id, ts);

CREATE TRIGGER audit_events_append_only_insert BEFORE INSERT ON audit_events
WHEN EXISTS (SELECT 1 FROM audit_events WHERE seq = NEW.seq)
BEGIN
  SELECT RAISE(ABORT, 'audit_append_only');
END;

CREATE TRIGGER audit_events_append_only_update BEFORE UPDATE ON audit_events
BEGIN
  SELECT RAISE(ABORT, 'audit_append_only');
END;

CREATE TRIGGER audit_events_append_only_delete BEFORE DELETE ON audit_events
BEGIN
  SELECT RAISE(ABORT, 'audit_append_only');
END;
