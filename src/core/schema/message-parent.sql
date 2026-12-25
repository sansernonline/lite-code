-- NFR-REL-01, NFR-PERF-04. A turn is followed from its question down; without this every step reads
-- the whole table.
CREATE INDEX ix_messages_parent ON messages (parent_id);
