-- ResumeForge initial SQLite schema (v1)
-- Non-secret settings, reference documents, application history, and Mode B Q&A sessions.

CREATE TABLE IF NOT EXISTS settings (
    key        TEXT PRIMARY KEY,
    value      TEXT NOT NULL,
    updated_at TEXT NOT NULL
);

CREATE TABLE IF NOT EXISTS reference_docs (
    id          TEXT PRIMARY KEY,
    title       TEXT NOT NULL,
    filename    TEXT NOT NULL,
    source_type TEXT NOT NULL,
    content     TEXT NOT NULL,
    word_count  INTEGER NOT NULL DEFAULT 0,
    tags_json   TEXT NOT NULL DEFAULT '[]',
    created_at  TEXT NOT NULL,
    updated_at  TEXT NOT NULL
);

CREATE TABLE IF NOT EXISTS applications (
    id                    TEXT PRIMARY KEY,
    company               TEXT NOT NULL,
    role                  TEXT NOT NULL,
    job_url               TEXT,
    status                TEXT NOT NULL DEFAULT 'Draft',
    mode                  TEXT NOT NULL,
    provider              TEXT NOT NULL,
    model_primary         TEXT NOT NULL,
    model_fast            TEXT,
    jd_text               TEXT NOT NULL,
    selected_ref_ids_json TEXT NOT NULL DEFAULT '[]',
    before_score_json     TEXT,
    after_score_json      TEXT,
    tailored_resume_json  TEXT,
    cover_letter_md       TEXT,
    verification_json     TEXT,
    review_json           TEXT,
    diff_json             TEXT,
    folder_path           TEXT,
    created_at            TEXT NOT NULL,
    updated_at            TEXT NOT NULL
);

CREATE INDEX IF NOT EXISTS idx_applications_company ON applications(company);
CREATE INDEX IF NOT EXISTS idx_applications_status ON applications(status);
CREATE INDEX IF NOT EXISTS idx_applications_created_at ON applications(created_at DESC);

CREATE TABLE IF NOT EXISTS qa_sessions (
    id              TEXT PRIMARY KEY,
    application_id  TEXT REFERENCES applications(id) ON DELETE CASCADE,
    question_id     TEXT NOT NULL,
    question_text   TEXT NOT NULL,
    classification  TEXT NOT NULL,
    target_gap      TEXT NOT NULL,
    answer_text     TEXT,
    skipped         INTEGER NOT NULL DEFAULT 0,
    saved_ref_id    TEXT,
    created_at      TEXT NOT NULL
);

CREATE INDEX IF NOT EXISTS idx_qa_sessions_app ON qa_sessions(application_id);
