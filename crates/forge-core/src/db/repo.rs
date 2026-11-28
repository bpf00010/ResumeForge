use chrono::Utc;
use rusqlite::{OptionalExtension, params};
use serde::{Deserialize, Serialize};

use crate::db::Database;
use crate::error::{ForgeError, Result};
use crate::scoring::MatchScore;
use crate::vault::ReferenceDoc;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum ApplicationStatus {
    Draft,
    Applied,
    Interviewing,
    Offer,
    Rejected,
    Archived,
}

impl ApplicationStatus {
    pub fn as_str(&self) -> &'static str {
        match self {
            Self::Draft => "Draft",
            Self::Applied => "Applied",
            Self::Interviewing => "Interviewing",
            Self::Offer => "Offer",
            Self::Rejected => "Rejected",
            Self::Archived => "Archived",
        }
    }

    pub fn parse(s: &str) -> Result<Self> {
        match s {
            "Draft" => Ok(Self::Draft),
            "Applied" => Ok(Self::Applied),
            "Interviewing" => Ok(Self::Interviewing),
            "Offer" => Ok(Self::Offer),
            "Rejected" => Ok(Self::Rejected),
            "Archived" => Ok(Self::Archived),
            other => Err(ForgeError::Validation(format!(
                "invalid application status: {other}"
            ))),
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "snake_case")]
pub enum ApplicationSort {
    #[default]
    Newest,
    HighestScore,
    CompanyAz,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ApplicationRecord {
    pub id: String,
    pub company: String,
    pub role: String,
    pub job_url: Option<String>,
    pub status: ApplicationStatus,
    pub mode: String,
    pub provider: String,
    pub model_primary: String,
    pub model_fast: Option<String>,
    pub jd_text: String,
    pub selected_ref_ids: Vec<String>,
    pub before_score: Option<MatchScore>,
    pub after_score: Option<MatchScore>,
    pub tailored_resume_json: Option<String>,
    pub cover_letter_md: Option<String>,
    pub verification_json: Option<String>,
    pub review_json: Option<String>,
    pub diff_json: Option<String>,
    pub folder_path: Option<String>,
    #[serde(default)]
    pub interview_notes: String,
    pub created_at: String,
    pub updated_at: String,
}

impl ApplicationRecord {
    pub fn effective_score(&self) -> u8 {
        self.after_score
            .as_ref()
            .or(self.before_score.as_ref())
            .map(|s| s.total)
            .unwrap_or(0)
    }
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct ApplicationFilter {
    pub query: Option<String>,
    pub status: Option<ApplicationStatus>,
    pub mode: Option<String>,
    pub min_score: Option<u8>,
    pub date_from: Option<String>,
    pub date_to: Option<String>,
    #[serde(default)]
    pub sort: ApplicationSort,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct QaSessionRecord {
    pub id: String,
    pub application_id: Option<String>,
    pub question_id: String,
    pub question_text: String,
    pub classification: String,
    pub target_gap: String,
    pub answer_text: Option<String>,
    pub skipped: bool,
    pub saved_ref_id: Option<String>,
    pub created_at: String,
}

const APP_SELECT_COLS: &str = "id, company, role, job_url, status, mode, provider, model_primary, model_fast,
                        jd_text, selected_ref_ids_json, before_score_json, after_score_json,
                        tailored_resume_json, cover_letter_md, verification_json, review_json,
                        diff_json, folder_path, interview_notes, created_at, updated_at";

impl Database {
    // --- Non-secret settings ---

    pub fn set_setting(&self, key: &str, value: &str) -> Result<()> {
        let now = Utc::now().to_rfc3339();
        self.with_conn(|conn| {
            conn.execute(
                "INSERT INTO settings (key, value, updated_at) VALUES (?1, ?2, ?3)
                 ON CONFLICT(key) DO UPDATE SET value = excluded.value, updated_at = excluded.updated_at",
                params![key, value, now],
            )?;
            Ok(())
        })
    }

    pub fn get_setting(&self, key: &str) -> Result<Option<String>> {
        self.with_conn(|conn| {
            let val = conn
                .query_row(
                    "SELECT value FROM settings WHERE key = ?1",
                    params![key],
                    |row| row.get(0),
                )
                .optional()?;
            Ok(val)
        })
    }

    pub fn list_settings(&self) -> Result<Vec<(String, String)>> {
        self.with_conn(|conn| {
            let mut stmt = conn.prepare("SELECT key, value FROM settings ORDER BY key ASC")?;
            let rows = stmt
                .query_map([], |row| Ok((row.get::<_, String>(0)?, row.get::<_, String>(1)?)))?
                .collect::<std::result::Result<Vec<_>, _>>()?;
            Ok(rows)
        })
    }

    // --- Reference Docs ---

    pub fn upsert_reference_doc(&self, doc: &ReferenceDoc) -> Result<()> {
        let tags_json = serde_json::to_string(&doc.tags)?;
        self.with_conn(|conn| {
            conn.execute(
                "INSERT INTO reference_docs (id, title, filename, source_type, content, word_count, tags_json, created_at, updated_at)
                 VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9)
                 ON CONFLICT(id) DO UPDATE SET
                   title = excluded.title,
                   filename = excluded.filename,
                   source_type = excluded.source_type,
                   content = excluded.content,
                   word_count = excluded.word_count,
                   tags_json = excluded.tags_json,
                   updated_at = excluded.updated_at",
                params![
                    doc.id,
                    doc.title,
                    doc.filename,
                    doc.source_type,
                    doc.content,
                    doc.word_count as i64,
                    tags_json,
                    doc.created_at,
                    doc.updated_at,
                ],
            )?;
            Ok(())
        })
    }

    pub fn next_reference_doc_id(&self) -> Result<String> {
        let existing = self.list_reference_docs()?;
        let mut max_num = 0usize;
        for doc in existing {
            if let Some(num) = doc.id.strip_prefix("ref_").and_then(|s| s.parse::<usize>().ok()) {
                max_num = max_num.max(num);
            }
        }
        Ok(format!("ref_{:02}", max_num + 1))
    }

    pub fn list_reference_docs(&self) -> Result<Vec<ReferenceDoc>> {
        self.with_conn(|conn| {
            let mut stmt = conn.prepare(
                "SELECT id, title, filename, source_type, content, word_count, tags_json, created_at, updated_at
                 FROM reference_docs ORDER BY id ASC",
            )?;
            let rows = stmt
                .query_map([], |row| {
                    let tags_json: String = row.get(6)?;
                    let tags: Vec<String> = serde_json::from_str(&tags_json).unwrap_or_default();
                    Ok(ReferenceDoc {
                        id: row.get(0)?,
                        title: row.get(1)?,
                        filename: row.get(2)?,
                        source_type: row.get(3)?,
                        content: row.get(4)?,
                        word_count: row.get::<_, i64>(5)?.max(0) as usize,
                        tags,
                        created_at: row.get(7)?,
                        updated_at: row.get(8)?,
                    })
                })?
                .collect::<std::result::Result<Vec<_>, _>>()?;
            Ok(rows)
        })
    }

    pub fn get_reference_docs_by_ids(&self, ids: &[String]) -> Result<Vec<ReferenceDoc>> {
        let all = self.list_reference_docs()?;
        Ok(all.into_iter().filter(|d| ids.contains(&d.id)).collect())
    }

    pub fn delete_reference_doc(&self, id: &str) -> Result<Option<ReferenceDoc>> {
        let existing = self
            .list_reference_docs()?
            .into_iter()
            .find(|d| d.id == id);
        self.with_conn(|conn| {
            conn.execute("DELETE FROM reference_docs WHERE id = ?1", params![id])?;
            Ok(())
        })?;
        Ok(existing)
    }

    // --- Applications & History ---

    pub fn save_application(&self, app: &ApplicationRecord) -> Result<()> {
        let selected_ref_ids_json = serde_json::to_string(&app.selected_ref_ids)?;
        let before_score_json = app
            .before_score
            .as_ref()
            .map(serde_json::to_string)
            .transpose()?;
        let after_score_json = app
            .after_score
            .as_ref()
            .map(serde_json::to_string)
            .transpose()?;

        self.with_conn(|conn| {
            conn.execute(
                "INSERT INTO applications (
                    id, company, role, job_url, status, mode, provider, model_primary, model_fast,
                    jd_text, selected_ref_ids_json, before_score_json, after_score_json,
                    tailored_resume_json, cover_letter_md, verification_json, review_json,
                    diff_json, folder_path, interview_notes, created_at, updated_at
                 ) VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11, ?12, ?13, ?14, ?15, ?16, ?17, ?18, ?19, ?20, ?21, ?22)
                 ON CONFLICT(id) DO UPDATE SET
                    company = excluded.company,
                    role = excluded.role,
                    job_url = excluded.job_url,
                    status = excluded.status,
                    mode = excluded.mode,
                    provider = excluded.provider,
                    model_primary = excluded.model_primary,
                    model_fast = excluded.model_fast,
                    jd_text = excluded.jd_text,
                    selected_ref_ids_json = excluded.selected_ref_ids_json,
                    before_score_json = excluded.before_score_json,
                    after_score_json = excluded.after_score_json,
                    tailored_resume_json = excluded.tailored_resume_json,
                    cover_letter_md = excluded.cover_letter_md,
                    verification_json = excluded.verification_json,
                    review_json = excluded.review_json,
                    diff_json = excluded.diff_json,
                    folder_path = excluded.folder_path,
                    interview_notes = excluded.interview_notes,
                    updated_at = excluded.updated_at",
                params![
                    app.id,
                    app.company,
                    app.role,
                    app.job_url,
                    app.status.as_str(),
                    app.mode,
                    app.provider,
                    app.model_primary,
                    app.model_fast,
                    app.jd_text,
                    selected_ref_ids_json,
                    before_score_json,
                    after_score_json,
                    app.tailored_resume_json,
                    app.cover_letter_md,
                    app.verification_json,
                    app.review_json,
                    app.diff_json,
                    app.folder_path,
                    app.interview_notes,
                    app.created_at,
                    app.updated_at,
                ],
            )?;
            Ok(())
        })
    }

    pub fn get_application(&self, id: &str) -> Result<ApplicationRecord> {
        self.with_conn(|conn| {
            let sql = format!("SELECT {APP_SELECT_COLS} FROM applications WHERE id = ?1");
            let mut stmt = conn.prepare(&sql)?;
            let rec = stmt
                .query_row(params![id], row_to_application)
                .optional()?
                .ok_or_else(|| ForgeError::NotFound(format!("application {id}")))?;
            Ok(rec)
        })
    }

    pub fn update_application_status(&self, id: &str, status: ApplicationStatus) -> Result<()> {
        let now = Utc::now().to_rfc3339();
        let affected = self.with_conn(|conn| {
            let n = conn.execute(
                "UPDATE applications SET status = ?1, updated_at = ?2 WHERE id = ?3",
                params![status.as_str(), now, id],
            )?;
            Ok(n)
        })?;
        if affected == 0 {
            return Err(ForgeError::NotFound(format!("application {id}")));
        }
        Ok(())
    }

    pub fn update_application_notes(&self, id: &str, notes: &str) -> Result<()> {
        let now = Utc::now().to_rfc3339();
        let affected = self.with_conn(|conn| {
            let n = conn.execute(
                "UPDATE applications SET interview_notes = ?1, updated_at = ?2 WHERE id = ?3",
                params![notes, now, id],
            )?;
            Ok(n)
        })?;
        if affected == 0 {
            return Err(ForgeError::NotFound(format!("application {id}")));
        }
        Ok(())
    }

    pub fn delete_application(&self, id: &str) -> Result<ApplicationRecord> {
        let existing = self.get_application(id)?;
        self.with_conn(|conn| {
            conn.execute("DELETE FROM applications WHERE id = ?1", params![id])?;
            Ok(())
        })?;
        Ok(existing)
    }

    pub fn search_applications(&self, filter: &ApplicationFilter) -> Result<Vec<ApplicationRecord>> {
        let all = self.with_conn(|conn| {
            let sql = format!("SELECT {APP_SELECT_COLS} FROM applications ORDER BY created_at DESC");
            let mut stmt = conn.prepare(&sql)?;
            let rows = stmt
                .query_map([], row_to_application)?
                .collect::<std::result::Result<Vec<_>, _>>()?;
            Ok(rows)
        })?;

        let q = filter.query.as_ref().map(|s| s.trim().to_lowercase());
        let mode_norm = filter
            .mode
            .as_deref()
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .map(normalize_mode_filter);

        let mut filtered: Vec<ApplicationRecord> = all
            .into_iter()
            .filter(|app| {
                if let Some(status) = filter.status
                    && app.status != status
                {
                    return false;
                }
                if let Some(m) = mode_norm
                    && normalize_mode_filter(&app.mode) != m
                {
                    return false;
                }
                if let Some(min_score) = filter.min_score
                    && app.effective_score() < min_score
                {
                    return false;
                }
                if let Some(from) = &filter.date_from
                    && app.created_at.as_str() < from.as_str()
                {
                    return false;
                }
                if let Some(to) = &filter.date_to
                    && app.created_at.as_str() > to.as_str()
                {
                    return false;
                }
                if let Some(q) = &q
                    && !q.is_empty()
                {
                    let hay = format!(
                        "{} {} {} {}",
                        app.company.to_lowercase(),
                        app.role.to_lowercase(),
                        app.jd_text.to_lowercase(),
                        app.interview_notes.to_lowercase()
                    );
                    if !hay.contains(q) {
                        return false;
                    }
                }
                true
            })
            .collect();

        match filter.sort {
            ApplicationSort::Newest => {
                filtered.sort_by(|a, b| b.created_at.cmp(&a.created_at));
            }
            ApplicationSort::HighestScore => {
                filtered.sort_by(|a, b| {
                    b.effective_score()
                        .cmp(&a.effective_score())
                        .then_with(|| b.created_at.cmp(&a.created_at))
                });
            }
            ApplicationSort::CompanyAz => {
                filtered.sort_by(|a, b| {
                    a.company
                        .to_lowercase()
                        .cmp(&b.company.to_lowercase())
                        .then_with(|| b.created_at.cmp(&a.created_at))
                });
            }
        }

        Ok(filtered)
    }

    // --- Mode B Q&A Sessions ---

    pub fn save_qa_sessions(&self, items: &[QaSessionRecord]) -> Result<()> {
        self.with_conn_mut(|conn| {
            let tx = conn.transaction()?;
            for item in items {
                tx.execute(
                    "INSERT INTO qa_sessions (
                        id, application_id, question_id, question_text, classification,
                        target_gap, answer_text, skipped, saved_ref_id, created_at
                     ) VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10)
                     ON CONFLICT(id) DO UPDATE SET
                        application_id = excluded.application_id,
                        answer_text = excluded.answer_text,
                        skipped = excluded.skipped,
                        saved_ref_id = excluded.saved_ref_id",
                    params![
                        item.id,
                        item.application_id,
                        item.question_id,
                        item.question_text,
                        item.classification,
                        item.target_gap,
                        item.answer_text,
                        if item.skipped { 1 } else { 0 },
                        item.saved_ref_id,
                        item.created_at,
                    ],
                )?;
            }
            tx.commit()?;
            Ok(())
        })
    }

    pub fn list_qa_sessions(&self, application_id: &str) -> Result<Vec<QaSessionRecord>> {
        self.with_conn(|conn| {
            let mut stmt = conn.prepare(
                "SELECT id, application_id, question_id, question_text, classification,
                        target_gap, answer_text, skipped, saved_ref_id, created_at
                 FROM qa_sessions WHERE application_id = ?1 ORDER BY question_id ASC",
            )?;
            let rows = stmt
                .query_map(params![application_id], |row| {
                    Ok(QaSessionRecord {
                        id: row.get(0)?,
                        application_id: row.get(1)?,
                        question_id: row.get(2)?,
                        question_text: row.get(3)?,
                        classification: row.get(4)?,
                        target_gap: row.get(5)?,
                        answer_text: row.get(6)?,
                        skipped: row.get::<_, i64>(7)? != 0,
                        saved_ref_id: row.get(8)?,
                        created_at: row.get(9)?,
                    })
                })?
                .collect::<std::result::Result<Vec<_>, _>>()?;
            Ok(rows)
        })
    }
}

fn normalize_mode_filter(m: &str) -> &'static str {
    match m.trim().to_lowercase().as_str() {
        "a" | "auto" => "auto",
        "b" | "qa" => "qa",
        "c" | "review" => "review",
        _ => "other",
    }
}

fn row_to_application(row: &rusqlite::Row<'_>) -> rusqlite::Result<ApplicationRecord> {
    let status_str: String = row.get(4)?;
    let selected_ref_ids_json: String = row.get(10)?;
    let before_score_json: Option<String> = row.get(11)?;
    let after_score_json: Option<String> = row.get(12)?;

    Ok(ApplicationRecord {
        id: row.get(0)?,
        company: row.get(1)?,
        role: row.get(2)?,
        job_url: row.get(3)?,
        status: ApplicationStatus::parse(&status_str).unwrap_or(ApplicationStatus::Draft),
        mode: row.get(5)?,
        provider: row.get(6)?,
        model_primary: row.get(7)?,
        model_fast: row.get(8)?,
        jd_text: row.get(9)?,
        selected_ref_ids: serde_json::from_str(&selected_ref_ids_json).unwrap_or_default(),
        before_score: before_score_json.and_then(|s| serde_json::from_str(&s).ok()),
        after_score: after_score_json.and_then(|s| serde_json::from_str(&s).ok()),
        tailored_resume_json: row.get(13)?,
        cover_letter_md: row.get(14)?,
        verification_json: row.get(15)?,
        review_json: row.get(16)?,
        diff_json: row.get(17)?,
        folder_path: row.get(18)?,
        interview_notes: row.get(19)?,
        created_at: row.get(20)?,
        updated_at: row.get(21)?,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn make_app(id: &str, company: &str, mode: &str, total: u8, created_at: &str) -> ApplicationRecord {
        let score = MatchScore::new(
            total.min(40),
            total.saturating_sub(total.min(40)).min(30),
            total.saturating_sub(total.min(70)).min(15),
            total.saturating_sub(total.min(85)).min(15),
            vec!["Rust".into()],
            vec![],
            vec![],
            "Verdict",
        )
        .unwrap();
        ApplicationRecord {
            id: id.into(),
            company: company.into(),
            role: "Rust Systems Engineer".into(),
            job_url: Some("https://example.com/job".into()),
            status: ApplicationStatus::Draft,
            mode: mode.into(),
            provider: "openwebui".into(),
            model_primary: "qwen2.5:14b".into(),
            model_fast: None,
            jd_text: "Looking for Rust and SQLite engineer".into(),
            selected_ref_ids: vec![],
            before_score: Some(score.clone()),
            after_score: Some(score),
            tailored_resume_json: None,
            cover_letter_md: None,
            verification_json: None,
            review_json: None,
            diff_json: None,
            folder_path: None,
            interview_notes: String::new(),
            created_at: created_at.into(),
            updated_at: created_at.into(),
        }
    }

    #[test]
    fn crud_applications_refs_and_search() {
        let db = Database::open_in_memory().unwrap();
        let now = Utc::now().to_rfc3339();

        let doc = ReferenceDoc {
            id: db.next_reference_doc_id().unwrap(),
            title: "Homelab K8s Notes".into(),
            filename: "homelab.md".into(),
            source_type: "markdown".into(),
            content: "Managed 3-node Talos cluster.".into(),
            word_count: 4,
            tags: vec!["k8s".into()],
            created_at: now.clone(),
            updated_at: now.clone(),
        };
        assert_eq!(doc.id, "ref_01");
        db.upsert_reference_doc(&doc).unwrap();
        assert_eq!(db.next_reference_doc_id().unwrap(), "ref_02");

        let app = make_app("app_1", "Acme Corp", "auto", 82, &now);
        db.save_application(&app).unwrap();
        db.update_application_status("app_1", ApplicationStatus::Applied)
            .unwrap();
        db.update_application_notes("app_1", "Phone screen with Alice on Friday.")
            .unwrap();

        let found = db
            .search_applications(&ApplicationFilter {
                query: Some("alice".into()),
                status: Some(ApplicationStatus::Applied),
                mode: Some("A".into()),
                min_score: Some(80),
                ..Default::default()
            })
            .unwrap();
        assert_eq!(found.len(), 1);
        assert_eq!(found[0].status, ApplicationStatus::Applied);
        assert_eq!(found[0].interview_notes, "Phone screen with Alice on Friday.");
    }

    #[test]
    fn search_sort_orders_and_cascade_delete() {
        let db = Database::open_in_memory().unwrap();
        db.save_application(&make_app("a1", "Zeta Systems", "auto", 70, "2026-11-20T10:00:00Z"))
            .unwrap();
        db.save_application(&make_app("a2", "Alpha Cloud", "qa", 90, "2026-11-22T10:00:00Z"))
            .unwrap();
        db.save_application(&make_app("a3", "Midland Labs", "review", 80, "2026-11-25T10:00:00Z"))
            .unwrap();

        db.save_qa_sessions(&[QaSessionRecord {
            id: "q1".into(),
            application_id: Some("a2".into()),
            question_id: "qa_01".into(),
            question_text: "Any Terraform?".into(),
            classification: "UNKNOWN".into(),
            target_gap: "Terraform".into(),
            answer_text: Some("Yes, 12 modules.".into()),
            skipped: false,
            saved_ref_id: None,
            created_at: "2026-11-22T10:00:00Z".into(),
        }])
        .unwrap();

        let by_score = db
            .search_applications(&ApplicationFilter {
                sort: ApplicationSort::HighestScore,
                ..Default::default()
            })
            .unwrap();
        assert_eq!(
            by_score.iter().map(|a| a.id.as_str()).collect::<Vec<_>>(),
            vec!["a2", "a3", "a1"]
        );

        let by_company = db
            .search_applications(&ApplicationFilter {
                sort: ApplicationSort::CompanyAz,
                ..Default::default()
            })
            .unwrap();
        assert_eq!(
            by_company.iter().map(|a| a.company.as_str()).collect::<Vec<_>>(),
            vec!["Alpha Cloud", "Midland Labs", "Zeta Systems"]
        );

        db.delete_application("a2").unwrap();
        assert!(db.get_application("a2").is_err());
        assert!(db.list_qa_sessions("a2").unwrap().is_empty());
    }
}
