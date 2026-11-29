use std::fs::{self, File};
use std::io::{Read, Write};
use std::path::Path;

use chrono::Utc;
use serde::{Deserialize, Serialize};
use zip::write::SimpleFileOptions;
use zip::{ZipArchive, ZipWriter};

use crate::db::Database;
use crate::error::{ForgeError, Result};
use crate::vault::{
    MASTER_RESUME_FILENAME, USER_BIO_FILENAME, VaultStore, atomic_write, sanitize_filename,
};

#[derive(Debug, Serialize, Deserialize)]
pub struct BackupManifest {
    pub format_version: u32,
    pub exported_at: String,
    pub credentials_excluded: bool,
    pub reference_doc_count: usize,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct BackupSummary {
    pub archive_path: String,
    pub exported_at: String,
    pub reference_doc_count: usize,
    pub included_files: Vec<String>,
}

/// Export `master_resume.yaml`, `user_bio.md`, mirrored `refs/`, and a consistent SQLite snapshot
/// (via `rusqlite::backup`) into a portable zip archive. Never exports Credential Manager secrets.
pub fn export_vault_backup(
    db: &Database,
    vault: &VaultStore,
    dest_zip_path: &Path,
) -> Result<BackupSummary> {
    if let Some(parent) = dest_zip_path.parent() {
        fs::create_dir_all(parent)?;
    }

    let temp_dir = tempfile::tempdir()?;
    let snapshot_db_path = temp_dir.path().join("resumeforge_snapshot.db");
    db.backup_to_path(&snapshot_db_path)?;

    let file = File::create(dest_zip_path)?;
    let mut zip = ZipWriter::new(file);
    let options = SimpleFileOptions::default().compression_method(zip::CompressionMethod::Deflated);

    let mut included_files = Vec::new();

    let master_path = vault.paths().master_resume_path();
    if master_path.is_file() {
        let bytes = fs::read(&master_path)?;
        let entry = format!("vault/{MASTER_RESUME_FILENAME}");
        zip.start_file(&entry, options)
            .map_err(|e| ForgeError::Io(std::io::Error::other(e.to_string())))?;
        zip.write_all(&bytes)?;
        included_files.push(entry);
    }

    let bio_path = vault.paths().user_bio_path();
    if bio_path.is_file() {
        let bytes = fs::read(&bio_path)?;
        let entry = format!("vault/{USER_BIO_FILENAME}");
        zip.start_file(&entry, options)
            .map_err(|e| ForgeError::Io(std::io::Error::other(e.to_string())))?;
        zip.write_all(&bytes)?;
        included_files.push(entry);
    }

    let refs_dir = &vault.paths().refs_dir;
    if refs_dir.is_dir() {
        for entry in fs::read_dir(refs_dir)? {
            let entry = entry?;
            let path = entry.path();
            if path.is_file()
                && let Some(name) = path.file_name().and_then(|s| s.to_str())
            {
                let zip_name = format!("vault/refs/{}", sanitize_filename(name));
                let bytes = fs::read(&path)?;
                zip.start_file(&zip_name, options)
                    .map_err(|e| ForgeError::Io(std::io::Error::other(e.to_string())))?;
                zip.write_all(&bytes)?;
                included_files.push(zip_name);
            }
        }
    }

    let db_bytes = fs::read(&snapshot_db_path)?;
    zip.start_file("db/resumeforge.db", options)
        .map_err(|e| ForgeError::Io(std::io::Error::other(e.to_string())))?;
    zip.write_all(&db_bytes)?;
    included_files.push("db/resumeforge.db".to_string());

    let ref_count = db.list_reference_docs()?.len();
    let exported_at = Utc::now().to_rfc3339();
    let manifest = BackupManifest {
        format_version: 1,
        exported_at: exported_at.clone(),
        credentials_excluded: true,
        reference_doc_count: ref_count,
    };
    let manifest_bytes = serde_json::to_vec_pretty(&manifest)?;
    zip.start_file("manifest.json", options)
        .map_err(|e| ForgeError::Io(std::io::Error::other(e.to_string())))?;
    zip.write_all(&manifest_bytes)?;
    included_files.push("manifest.json".to_string());

    zip.finish()
        .map_err(|e| ForgeError::Io(std::io::Error::other(e.to_string())))?;

    Ok(BackupSummary {
        archive_path: dest_zip_path.to_string_lossy().to_string(),
        exported_at,
        reference_doc_count: ref_count,
        included_files,
    })
}

/// Restore Vault files and SQLite database from a `.zip` backup created by `export_vault_backup`.
pub fn import_vault_backup(
    db: &Database,
    vault: &VaultStore,
    src_zip_path: &Path,
) -> Result<BackupSummary> {
    if !src_zip_path.is_file() {
        return Err(ForgeError::NotFound(format!(
            "backup archive not found: {}",
            src_zip_path.display()
        )));
    }

    vault.paths().ensure_dirs()?;
    let file = File::open(src_zip_path)?;
    let mut archive = ZipArchive::new(file)
        .map_err(|e| ForgeError::Validation(format!("invalid backup zip: {e}")))?;

    let mut has_db = false;
    let mut has_vault = false;
    for i in 0..archive.len() {
        let entry = archive
            .by_index(i)
            .map_err(|e| ForgeError::Validation(format!("corrupt zip entry: {e}")))?;
        let name = entry.name();
        if name == "db/resumeforge.db" {
            has_db = true;
        }
        if name.starts_with("vault/") {
            has_vault = true;
        }
    }
    if !has_db && !has_vault {
        return Err(ForgeError::Validation(
            "zip archive is not a valid ResumeForge vault backup".into(),
        ));
    }

    let temp_dir = tempfile::tempdir()?;
    let mut restored_files = Vec::new();
    let mut exported_at = Utc::now().to_rfc3339();

    for i in 0..archive.len() {
        let mut entry = archive
            .by_index(i)
            .map_err(|e| ForgeError::Validation(format!("corrupt zip entry: {e}")))?;
        if entry.is_dir() {
            continue;
        }
        let name = entry.name().to_string();
        let mut buf = Vec::new();
        entry.read_to_end(&mut buf)?;

        if name == "manifest.json" {
            if let Ok(m) = serde_json::from_slice::<BackupManifest>(&buf) {
                exported_at = m.exported_at;
            }
        } else if name == format!("vault/{MASTER_RESUME_FILENAME}") {
            atomic_write(&vault.paths().master_resume_path(), &buf)?;
            restored_files.push(name);
        } else if name == format!("vault/{USER_BIO_FILENAME}") {
            atomic_write(&vault.paths().user_bio_path(), &buf)?;
            restored_files.push(name);
        } else if let Some(rel) = name.strip_prefix("vault/refs/") {
            let safe = sanitize_filename(Path::new(rel).file_name().and_then(|s| s.to_str()).unwrap_or(rel));
            atomic_write(&vault.paths().refs_dir.join(safe), &buf)?;
            restored_files.push(name);
        } else if name == "db/resumeforge.db" {
            let temp_db = temp_dir.path().join("restore.db");
            fs::write(&temp_db, &buf)?;
            db.restore_from_path(&temp_db)?;
            restored_files.push(name);
        }
    }

    // Re-mirror all reference docs from SQLite to ensure consistency
    let docs = db.list_reference_docs()?;
    for doc in &docs {
        vault.mirror_reference_doc(doc)?;
    }

    Ok(BackupSummary {
        archive_path: src_zip_path.to_string_lossy().to_string(),
        exported_at,
        reference_doc_count: docs.len(),
        included_files: restored_files,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::db::repo::{ApplicationFilter, ApplicationRecord, ApplicationStatus};
    use crate::vault::AppPaths;

    #[test]
    fn backup_export_and_restore_preserves_vault_and_db_without_secrets() {
        let src_dir = tempfile::tempdir().unwrap();
        let src_paths = AppPaths::from_roots(&src_dir.path().join("app"), &src_dir.path().join("hist"));
        let src_vault = VaultStore::new(src_paths.clone());
        let src_db = Database::open(&src_paths.db_path).unwrap();
        src_vault.load_sample_engineering_vault(&src_db).unwrap();

        let now = Utc::now().to_rfc3339();
        src_db
            .save_application(&ApplicationRecord {
                id: "app_backup_1".into(),
                company: "BackupCo".into(),
                role: "Systems Engineer".into(),
                job_url: None,
                status: ApplicationStatus::Interviewing,
                mode: "auto".into(),
                provider: "ollama".into(),
                model_primary: "qwen2.5".into(),
                model_fast: None,
                jd_text: "Rust + SQLite".into(),
                selected_ref_ids: vec!["ref_01".into()],
                before_score: None,
                after_score: None,
                tailored_resume_json: None,
                cover_letter_md: None,
                verification_json: None,
                review_json: None,
                diff_json: None,
                folder_path: None,
                interview_notes: "Onsite scheduled".into(),
                created_at: now.clone(),
                updated_at: now,
            })
            .unwrap();

        let zip_path = src_dir.path().join("vault_backup.zip");
        let summary = export_vault_backup(&src_db, &src_vault, &zip_path).unwrap();
        assert_eq!(summary.reference_doc_count, 2);
        assert!(zip_path.exists());

        // Restore into a completely fresh vault + db
        let dst_dir = tempfile::tempdir().unwrap();
        let dst_paths = AppPaths::from_roots(&dst_dir.path().join("app"), &dst_dir.path().join("hist"));
        let dst_vault = VaultStore::new(dst_paths.clone());
        let dst_db = Database::open(&dst_paths.db_path).unwrap();

        let restored = import_vault_backup(&dst_db, &dst_vault, &zip_path).unwrap();
        assert_eq!(restored.reference_doc_count, 2);
        assert_eq!(dst_vault.load_master_resume().unwrap().basics.name, "Jordan Mercer");

        let apps = dst_db
            .search_applications(&ApplicationFilter::default())
            .unwrap();
        assert_eq!(apps.len(), 1);
        assert_eq!(apps[0].company, "BackupCo");
        assert_eq!(apps[0].interview_notes, "Onsite scheduled");
    }
}
