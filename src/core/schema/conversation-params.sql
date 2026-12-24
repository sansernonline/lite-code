-- DATA-DICTIONARY 4.4.2 params_json · FR-MDL-13
ALTER TABLE conversations ADD COLUMN params_json TEXT NOT NULL DEFAULT '{}' CHECK (json_valid(params_json));
