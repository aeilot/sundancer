-- 1.6 binds each downstream task to a particular successful upstream
-- attempt. Previous workers must refuse this store rather than run a
-- consumer with missing inputs. Existing grants have no transfer rights.
ALTER TABLE grants ADD COLUMN file_policy TEXT NOT NULL DEFAULT '{}';
ALTER TABLE attempts ADD COLUMN bound_inputs TEXT NOT NULL DEFAULT '[]';
PRAGMA user_version=12;
