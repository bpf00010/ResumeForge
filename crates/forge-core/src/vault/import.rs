use std::io::{Cursor, Read};
use std::path::Path;

use lopdf::Document as LoPdfDocument;
use zip::ZipArchive;

use crate::error::{ForgeError, Result};
use crate::vault::{
    Basics, BulletItem, CertificationEntry, EducationEntry, ExperienceEntry, MasterResume,
    SkillCategory, assign_canonical_ids,
};

/// Extract plain text from a `.txt`, `.md`, `.docx`, or `.pdf` file on disk.
pub fn extract_text_from_file(path: &Path) -> Result<String> {
    let ext = path
        .extension()
        .and_then(|e| e.to_str())
        .unwrap_or("")
        .to_lowercase();
    let bytes = std::fs::read(path)?;
    match ext.as_str() {
        "txt" | "md" | "yaml" | "yml" => String::from_utf8(bytes)
            .map_err(|e| ForgeError::Import(format!("invalid UTF-8 text file: {e}"))),
        "docx" => extract_docx_text(&bytes),
        "pdf" => extract_pdf_text(&bytes),
        other => Err(ForgeError::Import(format!(
            "unsupported import format '.{other}'; use .txt, .md, .docx, or .pdf"
        ))),
    }
}

/// Extract text paragraphs from a `.docx` archive (`word/document.xml`).
pub fn extract_docx_text(bytes: &[u8]) -> Result<String> {
    let reader = Cursor::new(bytes);
    let mut archive = ZipArchive::new(reader)
        .map_err(|e| ForgeError::Import(format!("failed to open docx zip archive: {e}")))?;
    let mut doc_xml = archive
        .by_name("word/document.xml")
        .map_err(|e| ForgeError::Import(format!("missing word/document.xml in docx: {e}")))?;
    let mut xml = String::new();
    doc_xml
        .read_to_string(&mut xml)
        .map_err(|e| ForgeError::Import(format!("failed reading document.xml: {e}")))?;

    Ok(strip_docx_xml(&xml))
}

fn strip_docx_xml(xml: &str) -> String {
    let with_breaks = xml
        .replace("</w:p>", "\n")
        .replace("<w:br/>", "\n")
        .replace("<w:tab/>", " ");
    let mut out = String::with_capacity(with_breaks.len() / 2);
    let mut in_tag = false;
    for ch in with_breaks.chars() {
        match ch {
            '<' => in_tag = true,
            '>' => in_tag = false,
            _ if !in_tag => out.push(ch),
            _ => {}
        }
    }
    let unescaped = out
        .replace("&amp;", "&")
        .replace("&lt;", "<")
        .replace("&gt;", ">")
        .replace("&quot;", "\"")
        .replace("&apos;", "'");
    unescaped
        .lines()
        .map(str::trim)
        .filter(|l| !l.is_empty())
        .collect::<Vec<_>>()
        .join("\n")
}

/// Extract clean text from PDF bytes using `lopdf`, preserving page order.
pub fn extract_pdf_text(bytes: &[u8]) -> Result<String> {
    let doc = LoPdfDocument::load_mem(bytes)
        .map_err(|e| ForgeError::Import(format!("failed to parse PDF: {e}")))?;
    let pages: Vec<u32> = doc.get_pages().keys().copied().collect();
    let text = doc
        .extract_text(&pages)
        .map_err(|e| ForgeError::Import(format!("failed to extract PDF text: {e}")))?;
    let cleaned = text
        .lines()
        .map(str::trim_end)
        .collect::<Vec<_>>()
        .join("\n")
        .trim()
        .to_string();
    Ok(cleaned)
}

/// Offline fallback parser turning pasted resume text into a clean `MasterResume` draft
/// with immutable IDs (without injecting fake placeholder labels).
pub fn parse_draft_master_resume(raw_text: &str) -> MasterResume {
    let lines: Vec<&str> = raw_text
        .lines()
        .map(str::trim)
        .filter(|l| !l.is_empty())
        .collect();

    let name = lines
        .first()
        .copied()
        .unwrap_or("")
        .split_whitespace()
        .collect::<Vec<_>>()
        .join(" ");

    let mut email = None;
    let mut phone = None;
    for line in lines.iter().take(6) {
        for tok in line.split(|c: char| c.is_whitespace() || c == '|' || c == ',') {
            if tok.contains('@') && tok.contains('.') && email.is_none() {
                email = Some(tok.to_string());
            } else if phone.is_none()
                && tok.chars().filter(|c| c.is_ascii_digit()).count() >= 10
            {
                phone = Some(tok.to_string());
            }
        }
    }

    let mut section = "header";
    let mut exp_bullets: Vec<String> = Vec::new();
    let mut exp_entries: Vec<ExperienceEntry> = Vec::new();
    let mut edu_entries: Vec<EducationEntry> = Vec::new();
    let mut cert_entries: Vec<CertificationEntry> = Vec::new();
    let mut skill_items: Vec<String> = Vec::new();
    let mut summary_lines: Vec<String> = Vec::new();

    let flush_bullets = |exp_entries: &mut Vec<ExperienceEntry>, bullets: &mut Vec<String>| {
        if bullets.is_empty() {
            return;
        }
        if let Some(last) = exp_entries.last_mut() {
            let exp_id = last.id.clone();
            let base = last.bullets.len();
            for (bi, text) in bullets.drain(..).enumerate() {
                last.bullets.push(BulletItem {
                    id: format!("{exp_id}_b{}", base + bi + 1),
                    text,
                    tags: vec![],
                });
            }
            return;
        }
        let idx = exp_entries.len() + 1;
        let exp_id = format!("exp_{idx:02}");
        let items = bullets
            .drain(..)
            .enumerate()
            .map(|(bi, text)| BulletItem {
                id: format!("{exp_id}_b{}", bi + 1),
                text,
                tags: vec![],
            })
            .collect();
        exp_entries.push(ExperienceEntry {
            id: exp_id,
            bullets: items,
            ..Default::default()
        });
    };

    for &line in lines.iter().skip(1) {
        let lower = line.to_lowercase();
        if lower == "summary" || lower == "profile" {
            section = "summary";
            continue;
        } else if lower == "experience" || lower == "work experience" {
            section = "experience";
            continue;
        } else if lower == "education" {
            flush_bullets(&mut exp_entries, &mut exp_bullets);
            section = "education";
            continue;
        } else if lower == "skills" || lower == "technical skills" {
            flush_bullets(&mut exp_entries, &mut exp_bullets);
            section = "skills";
            continue;
        } else if lower == "certifications" || lower == "certificates" {
            flush_bullets(&mut exp_entries, &mut exp_bullets);
            section = "certifications";
            continue;
        }

        let cleaned = line
            .trim_start_matches(['-', '*', '•', '·'])
            .trim()
            .to_string();
        match section {
            "summary" => summary_lines.push(cleaned),
            "experience" => {
                if line.starts_with('-') || line.starts_with('*') || line.starts_with('•') {
                    exp_bullets.push(cleaned);
                } else if exp_bullets.is_empty() && exp_entries.is_empty() {
                    let idx = exp_entries.len() + 1;
                    exp_entries.push(ExperienceEntry {
                        id: format!("exp_{idx:02}"),
                        company: cleaned,
                        ..Default::default()
                    });
                } else if let Some(last) = exp_entries.last_mut() {
                    if last.bullets.is_empty() && last.title.is_empty() {
                        last.title = cleaned;
                    } else {
                        flush_bullets(&mut exp_entries, &mut exp_bullets);
                        let idx = exp_entries.len() + 1;
                        exp_entries.push(ExperienceEntry {
                            id: format!("exp_{idx:02}"),
                            company: cleaned,
                            ..Default::default()
                        });
                    }
                }
            }
            "education" => {
                let idx = edu_entries.len() + 1;
                edu_entries.push(EducationEntry {
                    id: format!("edu_{idx:02}"),
                    institution: cleaned,
                    ..Default::default()
                });
            }
            "certifications" => {
                let idx = cert_entries.len() + 1;
                cert_entries.push(CertificationEntry {
                    id: format!("cert_{idx:02}"),
                    name: cleaned,
                    ..Default::default()
                });
            }
            "skills" => {
                for item in cleaned.split([',', '|', ';']) {
                    let s = item.trim();
                    if !s.is_empty() {
                        skill_items.push(s.to_string());
                    }
                }
            }
            _ => {
                if line.starts_with('-') || line.starts_with('*') || line.starts_with('•') {
                    exp_bullets.push(cleaned);
                }
            }
        }
    }

    flush_bullets(&mut exp_entries, &mut exp_bullets);

    let skills = if skill_items.is_empty() {
        vec![]
    } else {
        vec![SkillCategory {
            id: "skill_01".into(),
            category: "Technical Skills".into(),
            items: skill_items,
        }]
    };

    let mut draft = MasterResume {
        basics: Basics {
            name,
            email,
            phone,
            summary: if summary_lines.is_empty() {
                None
            } else {
                Some(summary_lines.join(" "))
            },
            ..Default::default()
        },
        experience: exp_entries,
        education: edu_entries,
        certifications: cert_entries,
        skills,
        ..Default::default()
    };
    assign_canonical_ids(&mut draft);
    draft
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::Write;

    #[test]
    fn parses_plain_text_into_valid_draft_master_resume_without_placeholders() {
        let raw = r#"
Alex Rivera
alex@example.com | 555-123-4567

Summary
Backend engineer focused on distributed systems.

Experience
Acme Cloud
Senior Engineer
- Reduced API p99 latency by 42% using Rust and Redis.
- Automated PostgreSQL failover across 3 regions.

Skills
Rust, PostgreSQL, Redis, Linux

Education
State University

Certifications
AWS Solutions Architect
"#;
        let draft = parse_draft_master_resume(raw);
        draft.validate_ids().unwrap();
        assert_eq!(draft.basics.name, "Alex Rivera");
        assert_eq!(draft.basics.email.as_deref(), Some("alex@example.com"));
        assert_eq!(draft.experience.len(), 1);
        assert_eq!(draft.experience[0].company, "Acme Cloud");
        assert_eq!(draft.experience[0].title, "Senior Engineer");
        assert_eq!(draft.experience[0].bullets[0].id, "exp_01_b1");
        let yaml = draft.to_yaml_string().unwrap();
        assert!(!yaml.contains("Verify Company"));
        assert!(!yaml.contains("YYYY-MM"));
    }

    #[test]
    fn extracts_docx_document_xml() {
        let mut buf = Vec::new();
        {
            let mut zip = zip::ZipWriter::new(Cursor::new(&mut buf));
            let options = zip::write::SimpleFileOptions::default();
            zip.start_file("word/document.xml", options).unwrap();
            zip.write_all(
                br#"<w:document><w:body><w:p><w:r><w:t>Jane Doe</w:t></w:r></w:p><w:p><w:r><w:t>Rust &amp; SQLite</w:t></w:r></w:p></w:body></w:document>"#,
            )
            .unwrap();
            zip.finish().unwrap();
        }
        let text = extract_docx_text(&buf).unwrap();
        assert_eq!(text, "Jane Doe\nRust & SQLite");
    }
}
