-- A missing source was never scanned. A source with no child rows was checked and empty.
CREATE TABLE IF NOT EXISTS collections (
    id INTEGER PRIMARY KEY,
    scan_id INTEGER NOT NULL REFERENCES os_scans(id) ON DELETE CASCADE,
    source TEXT NOT NULL CHECK (length(source) > 0)
) STRICT;
CREATE INDEX IF NOT EXISTS collections_by_scan ON collections(scan_id);

CREATE TABLE IF NOT EXISTS assets (
    id INTEGER PRIMARY KEY,
    collection_id INTEGER NOT NULL REFERENCES collections(id) ON DELETE CASCADE,
    name TEXT NOT NULL,
    path TEXT NOT NULL,
    version TEXT,
    evidence TEXT NOT NULL,
    installation TEXT NOT NULL,
    prefix TEXT,
    formula TEXT,
    CHECK ((installation = 'manual' AND prefix IS NULL AND formula IS NULL)
        OR (installation = 'homebrew' AND prefix IS NOT NULL AND formula IS NOT NULL))
) STRICT;
CREATE INDEX IF NOT EXISTS assets_by_collection ON assets(collection_id);

CREATE TABLE IF NOT EXISTS asset_aliases (
    id INTEGER PRIMARY KEY,
    asset_id INTEGER NOT NULL REFERENCES assets(id) ON DELETE CASCADE,
    path TEXT NOT NULL
) STRICT;
CREATE INDEX IF NOT EXISTS aliases_by_asset ON asset_aliases(asset_id);

CREATE TABLE IF NOT EXISTS collection_gaps (
    id INTEGER PRIMARY KEY,
    collection_id INTEGER NOT NULL REFERENCES collections(id) ON DELETE CASCADE,
    path TEXT NOT NULL,
    reason TEXT NOT NULL
) STRICT;
CREATE INDEX IF NOT EXISTS gaps_by_collection ON collection_gaps(collection_id);

CREATE TABLE IF NOT EXISTS path_choices (
    asset_id INTEGER PRIMARY KEY REFERENCES assets(id) ON DELETE CASCADE
) STRICT;

-- A candidate was checked and missing. Unchecked paths have no such evidence.
CREATE TABLE IF NOT EXISTS absent_paths (
    collection_id INTEGER NOT NULL REFERENCES collections(id) ON DELETE CASCADE,
    path TEXT NOT NULL CHECK (length(path) > 0),
    PRIMARY KEY (collection_id, path)
) STRICT;

-- Global tools have no PATH priority or executable aliases. Keep old asset rows intact.
CREATE TABLE IF NOT EXISTS global_packages (
    id INTEGER PRIMARY KEY,
    collection_id INTEGER NOT NULL REFERENCES collections(id) ON DELETE CASCADE,
    manager TEXT NOT NULL CHECK (manager IN ('composer', 'npm')),
    environment TEXT NOT NULL,
    name TEXT NOT NULL,
    version TEXT,
    path TEXT NOT NULL,
    evidence TEXT NOT NULL
) STRICT;
CREATE INDEX IF NOT EXISTS globals_by_collection ON global_packages(collection_id);

-- Only a fully read environment can establish absence of a package.
CREATE TABLE IF NOT EXISTS checked_environments (
    collection_id INTEGER NOT NULL REFERENCES collections(id) ON DELETE CASCADE,
    path TEXT NOT NULL CHECK (length(path) > 0),
    PRIMARY KEY (collection_id, path)
) STRICT;
