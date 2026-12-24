CREATE TABLE user_profile (
  id TEXT PRIMARY KEY, name TEXT NOT NULL,
  role TEXT NOT NULL CHECK (role IN ('coordinator','translator','sworn_translator')));
CREATE TABLE client (id TEXT PRIMARY KEY, name TEXT NOT NULL UNIQUE);
CREATE TABLE job (
  id TEXT PRIMARY KEY, title TEXT NOT NULL, client_id TEXT REFERENCES client(id),
  source_lang TEXT NOT NULL DEFAULT 'en', target_lang TEXT NOT NULL DEFAULT 'ar',
  digits TEXT NOT NULL DEFAULT 'western' CHECK (digits IN ('western','arabic_indic')),
  status TEXT NOT NULL CHECK (status IN ('intake','translating','review','approved','delivered')),
  created_at TEXT NOT NULL, updated_at TEXT NOT NULL);
CREATE TABLE document (
  id TEXT PRIMARY KEY, job_id TEXT NOT NULL REFERENCES job(id) ON DELETE CASCADE,
  kind TEXT NOT NULL CHECK (kind IN ('docx','xlsx','pptx','pdf','image')),
  original_name TEXT NOT NULL, sha256 TEXT NOT NULL, stored_path TEXT NOT NULL,
  word_count INTEGER, created_at TEXT NOT NULL);
CREATE TABLE segment (
  id TEXT PRIMARY KEY, document_id TEXT NOT NULL REFERENCES document(id) ON DELETE CASCADE,
  ord INTEGER NOT NULL, part TEXT NOT NULL, locator TEXT NOT NULL,
  kind TEXT NOT NULL CHECK (kind IN
    ('paragraph','cell','shape','seal','signature','handwriting','margin_note')),
  source_text TEXT NOT NULL, target_text TEXT,
  state TEXT NOT NULL DEFAULT 'pending' CHECK (state IN
    ('pending','running','drafted','edited','approved','failed')),
  attempt INTEGER NOT NULL DEFAULT 0, error TEXT,
  model_id TEXT, skill_id TEXT, updated_at TEXT NOT NULL,
  UNIQUE (document_id, ord));
CREATE INDEX segment_queue ON segment (state, document_id, ord);
CREATE TABLE term (
  id TEXT PRIMARY KEY, client_id TEXT REFERENCES client(id),
  source TEXT NOT NULL, source_fold TEXT NOT NULL, target TEXT NOT NULL,
  forbidden_json TEXT NOT NULL DEFAULT '[]',
  status TEXT NOT NULL DEFAULT 'proposed' CHECK (status IN ('proposed','approved','retired')),
  approved_by TEXT REFERENCES user_profile(id), approved_at TEXT,
  CHECK (status <> 'approved' OR approved_by IS NOT NULL));
CREATE INDEX term_lookup ON term (source_fold, status);
CREATE TABLE name_entry (
  id TEXT PRIMARY KEY, job_id TEXT NOT NULL REFERENCES job(id) ON DELETE CASCADE,
  source_name TEXT NOT NULL, target_name TEXT NOT NULL,
  approved_by TEXT REFERENCES user_profile(id), approved_at TEXT);
CREATE TABLE tm (
  id INTEGER PRIMARY KEY, client_id TEXT REFERENCES client(id),
  source TEXT NOT NULL, target TEXT NOT NULL,
  approved_by TEXT NOT NULL REFERENCES user_profile(id), approved_at TEXT NOT NULL);
CREATE VIRTUAL TABLE tm_fts USING fts5(source, content='tm', content_rowid='id');
CREATE TRIGGER tm_ai AFTER INSERT ON tm BEGIN
  INSERT INTO tm_fts(rowid, source) VALUES (new.id, new.source); END;
CREATE TRIGGER tm_ad AFTER DELETE ON tm BEGIN
  INSERT INTO tm_fts(tm_fts, rowid, source) VALUES ('delete', old.id, old.source); END;
CREATE TRIGGER tm_au AFTER UPDATE ON tm BEGIN
  INSERT INTO tm_fts(tm_fts, rowid, source) VALUES ('delete', old.id, old.source);
  INSERT INTO tm_fts(rowid, source) VALUES (new.id, new.source); END;
CREATE TABLE finding (
  id TEXT PRIMARY KEY, job_id TEXT NOT NULL REFERENCES job(id) ON DELETE CASCADE,
  segment_id TEXT REFERENCES segment(id) ON DELETE CASCADE,
  rule TEXT NOT NULL, severity TEXT NOT NULL CHECK (severity IN ('error','warning','info')),
  expected TEXT, found TEXT,
  status TEXT NOT NULL DEFAULT 'open' CHECK (status IN ('open','fixed','accepted')),
  reason TEXT, decided_by TEXT REFERENCES user_profile(id),
  CHECK (status <> 'accepted' OR (reason IS NOT NULL AND decided_by IS NOT NULL)));
CREATE TABLE audit (
  id INTEGER PRIMARY KEY AUTOINCREMENT, at TEXT NOT NULL, actor TEXT NOT NULL,
  action TEXT NOT NULL, entity TEXT NOT NULL, entity_id TEXT NOT NULL,
  detail_json TEXT NOT NULL DEFAULT '{}');
CREATE TABLE setting (key TEXT PRIMARY KEY, value TEXT NOT NULL);
CREATE TABLE agent_run (
  id TEXT PRIMARY KEY, job_id TEXT NOT NULL REFERENCES job(id) ON DELETE CASCADE,
  document_id TEXT REFERENCES document(id), request TEXT NOT NULL,
  provider TEXT NOT NULL, model TEXT NOT NULL, version_path TEXT,
  status TEXT NOT NULL CHECK (status IN ('running','waiting','done','stopped','failed','undone')),
  started_at TEXT NOT NULL, finished_at TEXT);
CREATE TABLE chat_message (
  id INTEGER PRIMARY KEY, job_id TEXT NOT NULL REFERENCES job(id) ON DELETE CASCADE,
  run_id TEXT REFERENCES agent_run(id),
  role TEXT NOT NULL CHECK (role IN ('user','assistant','tool')),
  content TEXT NOT NULL, created_at TEXT NOT NULL);
