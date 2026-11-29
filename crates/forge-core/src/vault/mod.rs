pub mod ai_import;
pub mod backup;
pub mod import;

use std::collections::{HashMap, HashSet};
use std::fs;
use std::path::{Path, PathBuf};

use directories::ProjectDirs;
use serde::{Deserialize, Serialize};

use crate::error::{ForgeError, Result};

/// Default file names inside the mirrored Vault directory (`%APPDATA%/ResumeForge/vault/`).
pub const MASTER_RESUME_FILENAME: &str = "master_resume.yaml";
pub const USER_BIO_FILENAME: &str = "user_bio.md";
pub const REFS_DIR_NAME: &str = "refs";

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, Default)]
pub struct Basics {
    #[serde(default, alias = "full_name")]
    pub name: String,
    #[serde(default)]
    pub first_name: Option<String>,
    #[serde(default)]
    pub middle_name: Option<String>,
    #[serde(default)]
    pub last_name: Option<String>,
    #[serde(default)]
    pub headline: Option<String>,
    #[serde(default)]
    pub email: Option<String>,
    #[serde(default)]
    pub phone: Option<String>,
    #[serde(default)]
    pub location: Option<String>,
    #[serde(default)]
    pub linkedin: Option<String>,
    #[serde(default)]
    pub github: Option<String>,
    #[serde(default)]
    pub website: Option<String>,
    #[serde(default)]
    pub work_authorization: Option<String>,
    #[serde(default)]
    pub clearance: Option<String>,
    #[serde(default)]
    pub summary: Option<String>,
}

impl Basics {
    /// Cleanly resolve the author's display name, trimming and collapsing extra whitespace
    /// so missing middle names or empty parts never create double spaces.
    pub fn display_name(&self) -> String {
        let raw = if !self.name.trim().is_empty() {
            self.name.clone()
        } else {
            [
                self.first_name.as_deref(),
                self.middle_name.as_deref(),
                self.last_name.as_deref(),
            ]
            .into_iter()
            .flatten()
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .collect::<Vec<_>>()
            .join(" ")
        };
        raw.split_whitespace().collect::<Vec<_>>().join(" ")
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, Default)]
pub struct BulletItem {
    #[serde(default)]
    pub id: String,
    #[serde(default)]
    pub text: String,
    #[serde(default)]
    pub tags: Vec<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, Default)]
pub struct ExperienceEntry {
    #[serde(default)]
    pub id: String,
    #[serde(default)]
    pub company: String,
    #[serde(default)]
    pub title: String,
    #[serde(default)]
    pub location: Option<String>,
    #[serde(default)]
    pub employment_type: Option<String>,
    #[serde(default)]
    pub start_date: String,
    #[serde(default)]
    pub end_date: Option<String>,
    #[serde(default)]
    pub is_current: bool,
    #[serde(default)]
    pub bullets: Vec<BulletItem>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, Default)]
pub struct ProjectEntry {
    #[serde(default)]
    pub id: String,
    #[serde(default)]
    pub name: String,
    #[serde(default)]
    pub subtitle_or_role: Option<String>,
    #[serde(default)]
    pub url: Option<String>,
    #[serde(default, alias = "tech_stack")]
    pub technologies: Vec<String>,
    #[serde(default)]
    pub start_date: Option<String>,
    #[serde(default)]
    pub end_date: Option<String>,
    #[serde(default)]
    pub bullets: Vec<BulletItem>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, Default)]
pub struct EducationEntry {
    #[serde(default)]
    pub id: String,
    #[serde(default)]
    pub institution: String,
    #[serde(default)]
    pub degree: String,
    #[serde(default, alias = "field_of_study")]
    pub field: Option<String>,
    #[serde(default)]
    pub location: Option<String>,
    #[serde(default)]
    pub start_date: Option<String>,
    #[serde(default, alias = "graduation_date")]
    pub end_date: Option<String>,
    #[serde(default)]
    pub gpa: Option<String>,
    #[serde(default)]
    pub honors_or_coursework: Vec<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, Default)]
pub struct CertificationEntry {
    #[serde(default)]
    pub id: String,
    #[serde(default)]
    pub name: String,
    #[serde(default)]
    pub issuer: Option<String>,
    #[serde(default, alias = "issue_date")]
    pub date: Option<String>,
    #[serde(default)]
    pub expiry_date: Option<String>,
    #[serde(default, alias = "credential_code")]
    pub credential_id: Option<String>,
    #[serde(default)]
    pub status: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, Default)]
pub struct SkillCategory {
    #[serde(default)]
    pub id: String,
    #[serde(default)]
    pub category: String,
    #[serde(default)]
    pub items: Vec<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, Default)]
pub struct AwardEntry {
    #[serde(default)]
    pub id: String,
    #[serde(default)]
    pub title: String,
    #[serde(default)]
    pub issuer: Option<String>,
    #[serde(default)]
    pub date: Option<String>,
    #[serde(default)]
    pub description: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, Default)]
pub struct VolunteerEntry {
    #[serde(default)]
    pub id: String,
    #[serde(default)]
    pub organization: String,
    #[serde(default)]
    pub role: String,
    #[serde(default)]
    pub location: Option<String>,
    #[serde(default)]
    pub start_date: Option<String>,
    #[serde(default)]
    pub end_date: Option<String>,
    #[serde(default)]
    pub bullets: Vec<BulletItem>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, Default)]
pub struct PublicationEntry {
    #[serde(default)]
    pub id: String,
    #[serde(default)]
    pub title: String,
    #[serde(default)]
    pub venue: Option<String>,
    #[serde(default)]
    pub date: Option<String>,
    #[serde(default)]
    pub url: Option<String>,
    #[serde(default)]
    pub authors: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, Default)]
pub struct LanguageEntry {
    #[serde(default)]
    pub id: String,
    #[serde(default)]
    pub language: String,
    #[serde(default)]
    pub proficiency: Option<String>,
}

/// Canonical Master Resume stored in `master_resume.yaml`.
/// Every entity and bullet carries an immutable ID (`exp_01`, `exp_01_b1`, `proj_01`, ...).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, Default)]
pub struct MasterResume {
    #[serde(default)]
    pub basics: Basics,
    #[serde(default)]
    pub experience: Vec<ExperienceEntry>,
    #[serde(default)]
    pub projects: Vec<ProjectEntry>,
    #[serde(default)]
    pub education: Vec<EducationEntry>,
    #[serde(default)]
    pub certifications: Vec<CertificationEntry>,
    #[serde(default)]
    pub skills: Vec<SkillCategory>,
    #[serde(default)]
    pub awards: Vec<AwardEntry>,
    #[serde(default)]
    pub leadership_and_volunteer: Vec<VolunteerEntry>,
    #[serde(default)]
    pub publications: Vec<PublicationEntry>,
    #[serde(default)]
    pub languages: Vec<LanguageEntry>,
}

/// Remove stray Markdown/LaTeX backslash escapes (`\$`, `\#`, `\%`, `\&`, `\*`, `\_`, `\[`, `\]`)
/// so `$200k+`, `C#`, and `100%` stay clean plain UTF-8 text in both Vault YAML and PDFs.
pub fn unescape_stray_markdown(input: &str) -> String {
    let trimmed = input.trim();
    if !trimmed.contains('\\') {
        return trimmed.to_string();
    }
    let mut out = String::with_capacity(trimmed.len());
    let mut chars = trimmed.chars().peekable();
    while let Some(ch) = chars.next() {
        if ch == '\\'
            && let Some(&next) = chars.peek()
            && matches!(next, '$' | '#' | '%' | '&' | '*' | '_' | '[' | ']')
        {
            out.push(next);
            chars.next();
            continue;
        }
        out.push(ch);
    }
    out
}

/// Normalize ASCII hyphen / double-hyphen / unspaced en-dash separators inside date ranges
/// into spaced en-dashes (`August 2024 – May 2025`, `May 2025 – Present`).
pub fn normalize_date_range_dashes(input: &str) -> String {
    let trimmed = input.trim();
    if trimmed.is_empty() {
        return String::new();
    }
    // Check explicit spaced / double separators first, plus unspaced `en-dash`
    for sep in [" – ", " — ", " -- ", " - ", "--", "–", "—"] {
        if let Some((left, right)) = trimmed.split_once(sep) {
            let l = left.trim();
            let r = right.trim();
            if !l.is_empty() && !r.is_empty() {
                return format!("{l} – {r}");
            }
        }
    }
    trimmed.to_string()
}

/// Format human-readable date ranges cleanly without introducing placeholder strings.
pub fn format_date_range(
    start: Option<&str>,
    end: Option<&str>,
    is_current: bool,
) -> Option<String> {
    let s = start.map(str::trim).filter(|v| !v.is_empty());
    let e = end.map(str::trim).filter(|v| !v.is_empty());
    match (s, e) {
        (Some(s), Some(e)) => Some(format!("{s} – {e}")),
        (Some(s), None) if is_current => Some(format!("{s} – Present")),
        (Some(s), None) => Some(normalize_date_range_dashes(s)),
        (None, Some(e)) => Some(normalize_date_range_dashes(e)),
        (None, None) if is_current => Some("Present".to_string()),
        (None, None) => None,
    }
}

/// Deterministically assign canonical immutable IDs across all sections and clean
/// accidental placeholder text or extra whitespace in `MasterResume`.
pub fn assign_canonical_ids(resume: &mut MasterResume) {
    resume.basics.name = resume.basics.display_name();
    scrub_placeholder(&mut resume.basics.headline);
    if let Some(ref mut summary) = resume.basics.summary {
        *summary = unescape_stray_markdown(summary);
    }

    for (i, exp) in resume.experience.iter_mut().enumerate() {
        let id = format!("exp_{:02}", i + 1);
        exp.id = id.clone();
        exp.company = clean_placeholder_str(&exp.company);
        exp.title = clean_placeholder_str(&exp.title);
        exp.start_date = clean_placeholder_str(&exp.start_date);
        scrub_placeholder(&mut exp.end_date);
        if exp
            .end_date
            .as_deref()
            .is_some_and(|e| e.eq_ignore_ascii_case("present") || e.eq_ignore_ascii_case("current"))
        {
            exp.is_current = true;
        }
        for (bi, b) in exp.bullets.iter_mut().enumerate() {
            b.id = format!("{id}_b{}", bi + 1);
            b.text = unescape_stray_markdown(&b.text);
        }
    }

    for (i, proj) in resume.projects.iter_mut().enumerate() {
        let id = format!("proj_{:02}", i + 1);
        proj.id = id.clone();
        proj.name = clean_placeholder_str(&proj.name);
        for (bi, b) in proj.bullets.iter_mut().enumerate() {
            b.id = format!("{id}_b{}", bi + 1);
            b.text = unescape_stray_markdown(&b.text);
        }
    }

    for (i, edu) in resume.education.iter_mut().enumerate() {
        edu.id = format!("edu_{:02}", i + 1);
        edu.institution = clean_placeholder_str(&edu.institution);
        edu.degree = clean_placeholder_str(&edu.degree);
        scrub_placeholder(&mut edu.start_date);
        scrub_placeholder(&mut edu.end_date);
    }

    for (i, cert) in resume.certifications.iter_mut().enumerate() {
        cert.id = format!("cert_{:02}", i + 1);
        cert.name = clean_placeholder_str(&cert.name);
        scrub_placeholder(&mut cert.date);
    }

    for (i, skill) in resume.skills.iter_mut().enumerate() {
        skill.id = format!("skill_{:02}", i + 1);
    }

    for (i, award) in resume.awards.iter_mut().enumerate() {
        award.id = format!("award_{:02}", i + 1);
    }

    for (i, vol) in resume.leadership_and_volunteer.iter_mut().enumerate() {
        let id = format!("vol_{:02}", i + 1);
        vol.id = id.clone();
        for (bi, b) in vol.bullets.iter_mut().enumerate() {
            b.id = format!("{id}_b{}", bi + 1);
            b.text = b.text.trim().to_string();
        }
    }

    for (i, pub_entry) in resume.publications.iter_mut().enumerate() {
        pub_entry.id = format!("pub_{:02}", i + 1);
    }

    for (i, lang) in resume.languages.iter_mut().enumerate() {
        lang.id = format!("lang_{:02}", i + 1);
    }
}

fn has_placeholder_marker(s: &str) -> Option<&'static str> {
    let lower = s.trim().to_lowercase();
    for marker in [
        "verify company",
        "verify role",
        "verify title",
        "verify degree",
        "imported role",
        "imported title",
        "yyyy-mm",
    ] {
        if lower.contains(marker) {
            return Some(marker);
        }
    }
    None
}

/// Inspect `MasterResume` for broken importer placeholders (`Verify Company`, `Verify Role`,
/// `Verify Degree`, `Imported Role`, `YYYY-MM`, etc.) so Workspace & Vault can warn or block
/// before compiling PDFs.
pub fn detect_placeholders(resume: &MasterResume) -> Vec<String> {
    let mut hits = Vec::new();
    let mut check = |loc: &str, val: &str| {
        if let Some(marker) = has_placeholder_marker(val) {
            hits.push(format!("{loc} contains placeholder '{marker}' ({})", val.trim()));
        }
    };

    check("basics.name", &resume.basics.name);
    if let Some(h) = &resume.basics.headline {
        check("basics.headline", h);
    }
    if let Some(s) = &resume.basics.summary {
        check("basics.summary", s);
    }
    for (i, exp) in resume.experience.iter().enumerate() {
        let tag = if exp.id.is_empty() { format!("exp_{:02}", i + 1) } else { exp.id.clone() };
        check(&format!("{tag}.company"), &exp.company);
        check(&format!("{tag}.title"), &exp.title);
        check(&format!("{tag}.start_date"), &exp.start_date);
        if let Some(e) = &exp.end_date {
            check(&format!("{tag}.end_date"), e);
        }
    }
    for (i, proj) in resume.projects.iter().enumerate() {
        let tag = if proj.id.is_empty() { format!("proj_{:02}", i + 1) } else { proj.id.clone() };
        check(&format!("{tag}.name"), &proj.name);
    }
    for (i, edu) in resume.education.iter().enumerate() {
        let tag = if edu.id.is_empty() { format!("edu_{:02}", i + 1) } else { edu.id.clone() };
        check(&format!("{tag}.institution"), &edu.institution);
        check(&format!("{tag}.degree"), &edu.degree);
        if let Some(d) = &edu.start_date {
            check(&format!("{tag}.start_date"), d);
        }
        if let Some(d) = &edu.end_date {
            check(&format!("{tag}.end_date"), d);
        }
    }
    for (i, cert) in resume.certifications.iter().enumerate() {
        let tag = if cert.id.is_empty() { format!("cert_{:02}", i + 1) } else { cert.id.clone() };
        check(&format!("{tag}.name"), &cert.name);
    }
    hits
}

fn clean_placeholder_str(s: &str) -> String {
    let trimmed = s.trim();
    if has_placeholder_marker(trimmed).is_some() {
        String::new()
    } else {
        trimmed.to_string()
    }
}

fn scrub_placeholder(opt: &mut Option<String>) {
    if let Some(val) = opt {
        let cleaned = clean_placeholder_str(val);
        if cleaned.is_empty() {
            *opt = None;
        } else {
            *val = cleaned;
        }
    }
}

impl MasterResume {
    pub fn from_yaml_str(yaml: &str) -> Result<Self> {
        let parsed: Self = serde_yaml::from_str(yaml)?;
        parsed.validate_ids()?;
        Ok(parsed)
    }

    pub fn to_yaml_string(&self) -> Result<String> {
        self.validate_ids()?;
        Ok(serde_yaml::to_string(self)?)
    }

    /// Verify all entity and bullet IDs are non-empty and globally unique.
    pub fn validate_ids(&self) -> Result<()> {
        let mut seen = HashSet::new();
        let mut insert_id = |id: &str| -> Result<()> {
            let trimmed = id.trim();
            if trimmed.is_empty() {
                return Err(ForgeError::Validation("empty vault entity ID".into()));
            }
            if !seen.insert(trimmed.to_string()) {
                return Err(ForgeError::Validation(format!(
                    "duplicate vault entity ID: {trimmed}"
                )));
            }
            Ok(())
        };

        for exp in &self.experience {
            insert_id(&exp.id)?;
            for b in &exp.bullets {
                insert_id(&b.id)?;
            }
        }
        for proj in &self.projects {
            insert_id(&proj.id)?;
            for b in &proj.bullets {
                insert_id(&b.id)?;
            }
        }
        for edu in &self.education {
            insert_id(&edu.id)?;
        }
        for cert in &self.certifications {
            insert_id(&cert.id)?;
        }
        for skill in &self.skills {
            insert_id(&skill.id)?;
        }
        for award in &self.awards {
            insert_id(&award.id)?;
        }
        for vol in &self.leadership_and_volunteer {
            insert_id(&vol.id)?;
            for b in &vol.bullets {
                insert_id(&b.id)?;
            }
        }
        for pub_item in &self.publications {
            insert_id(&pub_item.id)?;
        }
        for lang in &self.languages {
            insert_id(&lang.id)?;
        }
        Ok(())
    }

    /// Build a map from every vault ID (`exp_01`, `exp_01_b1`, `proj_01`, etc.) to its verified text.
    pub fn source_text_map(&self) -> HashMap<String, String> {
        let mut map = HashMap::new();
        if let Some(summary) = &self.basics.summary {
            map.insert("sum_01".to_string(), summary.clone());
            map.insert("basics_summary".to_string(), summary.clone());
        }
        for exp in &self.experience {
            let dates = format_date_range(
                Some(&exp.start_date),
                exp.end_date.as_deref(),
                exp.is_current,
            )
            .unwrap_or_default();
            let mut combined = format!("{} {} {}", exp.title, exp.company, dates);
            for b in &exp.bullets {
                map.insert(b.id.clone(), b.text.clone());
                combined.push(' ');
                combined.push_str(&b.text);
            }
            map.insert(exp.id.clone(), combined);
        }
        for proj in &self.projects {
            let mut combined = format!("{} {}", proj.name, proj.technologies.join(" "));
            for b in &proj.bullets {
                map.insert(b.id.clone(), b.text.clone());
                combined.push(' ');
                combined.push_str(&b.text);
            }
            map.insert(proj.id.clone(), combined);
        }
        for edu in &self.education {
            let text = format!(
                "{} {} {} {} {} {} {}",
                edu.institution,
                edu.degree,
                edu.field.as_deref().unwrap_or(""),
                edu.start_date.as_deref().unwrap_or(""),
                edu.end_date.as_deref().unwrap_or(""),
                edu.gpa.as_deref().unwrap_or(""),
                edu.honors_or_coursework.join(", ")
            );
            map.insert(edu.id.clone(), text);
        }
        for cert in &self.certifications {
            let text = format!(
                "{} {} {} {} {}",
                cert.name,
                cert.issuer.as_deref().unwrap_or(""),
                cert.credential_id.as_deref().unwrap_or(""),
                cert.date.as_deref().unwrap_or(""),
                cert.status.as_deref().unwrap_or("")
            );
            map.insert(cert.id.clone(), text);
        }
        for skill in &self.skills {
            map.insert(
                skill.id.clone(),
                format!("{}: {}", skill.category, skill.items.join(", ")),
            );
        }
        for award in &self.awards {
            map.insert(
                award.id.clone(),
                format!(
                    "{} {} {} {}",
                    award.title,
                    award.issuer.as_deref().unwrap_or(""),
                    award.date.as_deref().unwrap_or(""),
                    award.description.as_deref().unwrap_or("")
                ),
            );
        }
        for vol in &self.leadership_and_volunteer {
            let mut combined = format!("{} {}", vol.role, vol.organization);
            for b in &vol.bullets {
                map.insert(b.id.clone(), b.text.clone());
                combined.push(' ');
                combined.push_str(&b.text);
            }
            map.insert(vol.id.clone(), combined);
        }
        for p in &self.publications {
            map.insert(
                p.id.clone(),
                format!(
                    "{} {} {}",
                    p.title,
                    p.venue.as_deref().unwrap_or(""),
                    p.date.as_deref().unwrap_or("")
                ),
            );
        }
        for l in &self.languages {
            map.insert(
                l.id.clone(),
                format!("{} {}", l.language, l.proficiency.as_deref().unwrap_or("")),
            );
        }
        map
    }

    /// Return the combined plain text of the master resume for allowlist & scoring checks.
    pub fn full_corpus(&self) -> String {
        let mut parts = Vec::new();
        if let Some(h) = &self.basics.headline {
            parts.push(h.clone());
        }
        if let Some(s) = &self.basics.summary {
            parts.push(s.clone());
        }
        for exp in &self.experience {
            parts.push(format!("{} at {}", exp.title, exp.company));
            for b in &exp.bullets {
                parts.push(b.text.clone());
            }
        }
        for proj in &self.projects {
            parts.push(proj.name.clone());
            parts.push(proj.technologies.join(", "));
            for b in &proj.bullets {
                parts.push(b.text.clone());
            }
        }
        for edu in &self.education {
            parts.push(format!(
                "{} {} {} {}",
                edu.institution,
                edu.degree,
                edu.field.as_deref().unwrap_or(""),
                edu.honors_or_coursework.join(", ")
            ));
        }
        for cert in &self.certifications {
            parts.push(format!(
                "{} {}",
                cert.name,
                cert.credential_id.as_deref().unwrap_or("")
            ));
        }
        for skill in &self.skills {
            parts.push(skill.items.join(", "));
        }
        for award in &self.awards {
            parts.push(award.title.clone());
        }
        for vol in &self.leadership_and_volunteer {
            parts.push(format!("{} {}", vol.role, vol.organization));
            for b in &vol.bullets {
                parts.push(b.text.clone());
            }
        }
        for p in &self.publications {
            parts.push(p.title.clone());
        }
        for l in &self.languages {
            parts.push(l.language.clone());
        }
        parts.join("\n")
    }
}

/// User Bio & Writing Style Anchor (`user_bio.md`).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, Default)]
pub struct UserBio {
    pub raw_markdown: String,
    pub style_samples: Vec<String>,
}

impl UserBio {
    pub fn from_markdown(md: &str) -> Self {
        let style_samples = extract_style_samples(md);
        Self {
            raw_markdown: md.to_string(),
            style_samples,
        }
    }
}

fn extract_style_samples(md: &str) -> Vec<String> {
    let mut in_section = false;
    let mut samples = Vec::new();
    let mut current = String::new();

    for line in md.lines() {
        let trimmed = line.trim();
        if trimmed.starts_with('#') {
            let heading = trimmed.trim_start_matches('#').trim().to_lowercase();
            if heading.contains("writing style samples") {
                in_section = true;
                continue;
            } else if in_section {
                break;
            }
        }
        if !in_section {
            continue;
        }
        if let Some(bullet) = trimmed.strip_prefix("- ").or_else(|| trimmed.strip_prefix("* ")) {
            if !current.trim().is_empty() {
                samples.push(current.trim().to_string());
                current.clear();
            }
            samples.push(bullet.trim().to_string());
        } else if trimmed.is_empty() {
            if !current.trim().is_empty() {
                samples.push(current.trim().to_string());
                current.clear();
            }
        } else {
            if !current.is_empty() {
                current.push(' ');
            }
            current.push_str(trimmed);
        }
    }
    if !current.trim().is_empty() {
        samples.push(current.trim().to_string());
    }
    samples
}

/// Reference Material / Extra Certification stored in Vault & SQLite.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ReferenceDoc {
    pub id: String,
    pub title: String,
    pub filename: String,
    pub source_type: String,
    pub content: String,
    pub word_count: usize,
    #[serde(default)]
    pub tags: Vec<String>,
    pub created_at: String,
    pub updated_at: String,
}

/// A verified Q&A answer supplied during Mode B that can be referenced by `qa_<id>`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct QaAnswerSource {
    pub id: String,
    pub question: String,
    pub answer: String,
}

/// Combined grounding bundle passed to verification and prompt construction.
#[derive(Debug, Clone)]
pub struct GroundingContext {
    pub master_resume: MasterResume,
    pub user_bio: UserBio,
    pub reference_docs: Vec<ReferenceDoc>,
    pub qa_answers: Vec<QaAnswerSource>,
}

impl GroundingContext {
    /// Map every valid `source_id` (`exp_01_b1`, `user_bio`, `ref_01`, `qa_01`, ...) to its full text.
    pub fn source_text_map(&self) -> HashMap<String, String> {
        let mut map = self.master_resume.source_text_map();
        if !self.user_bio.raw_markdown.trim().is_empty() {
            map.insert("user_bio".to_string(), self.user_bio.raw_markdown.clone());
        }
        for doc in &self.reference_docs {
            map.insert(doc.id.clone(), format!("{}\n{}", doc.title, doc.content));
        }
        for qa in &self.qa_answers {
            if !qa.answer.trim().is_empty() {
                map.insert(qa.id.clone(), format!("{}\n{}", qa.question, qa.answer));
            }
        }
        map
    }

    /// Combined text of all authoritative sources for allowlist & voice exception checks.
    pub fn combined_corpus(&self) -> String {
        let mut parts = vec![
            self.master_resume.full_corpus(),
            self.user_bio.raw_markdown.clone(),
        ];
        for doc in &self.reference_docs {
            parts.push(format!("{}\n{}", doc.title, doc.content));
        }
        for qa in &self.qa_answers {
            if !qa.answer.trim().is_empty() {
                parts.push(qa.answer.clone());
            }
        }
        parts.join("\n")
    }

    /// Corpus strictly from author-owned static files (`master_resume` + `user_bio`) used for
    /// cliché allowlist exceptions (so words the author actually uses are never flagged).
    pub fn author_voice_corpus(&self) -> String {
        format!(
            "{}\n{}",
            self.master_resume.full_corpus(),
            self.user_bio.raw_markdown
        )
    }
}

/// Resolved directories for ResumeForge persistence.
#[derive(Debug, Clone)]
pub struct AppPaths {
    pub data_dir: PathBuf,
    pub vault_dir: PathBuf,
    pub refs_dir: PathBuf,
    pub db_path: PathBuf,
    pub history_dir: PathBuf,
    pub logs_dir: PathBuf,
}

impl AppPaths {
    /// Resolve default Windows/desktop paths (`%APPDATA%/ResumeForge` + `~/ResumeForge/history`).
    pub fn default_paths() -> Result<Self> {
        let proj = ProjectDirs::from("", "", "ResumeForge").ok_or_else(|| {
            ForgeError::Io(std::io::Error::new(
                std::io::ErrorKind::NotFound,
                "could not resolve user application data directory",
            ))
        })?;
        let data_dir = proj.data_dir().to_path_buf();
        let home_dir = directories::UserDirs::new()
            .map(|u| u.home_dir().to_path_buf())
            .unwrap_or_else(|| data_dir.clone());
        Ok(Self::from_roots(
            &data_dir,
            &home_dir.join("ResumeForge").join("history"),
        ))
    }

    /// Construct deterministic paths under custom roots (used in tests and custom settings).
    pub fn from_roots(data_dir: &Path, history_dir: &Path) -> Self {
        let vault_dir = data_dir.join("vault");
        let refs_dir = vault_dir.join(REFS_DIR_NAME);
        let db_path = data_dir.join("resumeforge.db");
        let logs_dir = data_dir.join("logs");
        Self {
            data_dir: data_dir.to_path_buf(),
            vault_dir,
            refs_dir,
            db_path,
            history_dir: history_dir.to_path_buf(),
            logs_dir,
        }
    }

    pub fn last_llm_error_log_path(&self) -> PathBuf {
        self.logs_dir.join("last_llm_error.json")
    }

    pub fn master_resume_path(&self) -> PathBuf {
        self.vault_dir.join(MASTER_RESUME_FILENAME)
    }

    pub fn user_bio_path(&self) -> PathBuf {
        self.vault_dir.join(USER_BIO_FILENAME)
    }

    pub fn ensure_dirs(&self) -> Result<()> {
        fs::create_dir_all(&self.data_dir)?;
        fs::create_dir_all(&self.vault_dir)?;
        fs::create_dir_all(&self.refs_dir)?;
        fs::create_dir_all(&self.history_dir)?;
        fs::create_dir_all(&self.logs_dir)?;
        Ok(())
    }
}

/// Manages reading/writing mirrored Vault files (`master_resume.yaml`, `user_bio.md`, `refs/`).
#[derive(Debug, Clone)]
pub struct VaultStore {
    paths: AppPaths,
}

impl VaultStore {
    pub fn new(paths: AppPaths) -> Self {
        Self { paths }
    }

    pub fn paths(&self) -> &AppPaths {
        &self.paths
    }

    pub fn master_resume_exists(&self) -> bool {
        self.paths.master_resume_path().exists()
    }

    pub fn is_vault_empty(&self) -> bool {
        let path = self.paths.master_resume_path();
        if !path.is_file() {
            return true;
        }
        match fs::read_to_string(&path) {
            Ok(raw) => raw.trim().is_empty(),
            Err(_) => true,
        }
    }

    /// Populate realistic sample Master Resume, User Bio, and 2 Reference Docs in Vault + SQLite.
    pub fn load_sample_engineering_vault(&self, db: &crate::db::Database) -> Result<()> {
        self.paths.ensure_dirs()?;
        self.save_master_resume(&sample_master_resume())?;
        self.save_user_bio(SAMPLE_USER_BIO)?;

        let now = chrono::Utc::now().to_rfc3339();
        let ref_1 = ReferenceDoc {
            id: "ref_01".into(),
            title: "Telemetry Daemon Architecture Write-Up".into(),
            filename: "telemetry_architecture.md".into(),
            source_type: "markdown".into(),
            content: "Designed a bounded lock-free ring buffer and async Tokio ingestion pipeline in Rust handling 45,000 events/sec with zero dropped frames under burst load. Reduced RSS memory footprint by 38% compared to the legacy Python collector by eliminating per-message heap allocations.".into(),
            word_count: 42,
            tags: vec!["rust".into(), "architecture".into()],
            created_at: now.clone(),
            updated_at: now.clone(),
        };
        let ref_2 = ReferenceDoc {
            id: "ref_02".into(),
            title: "Homelab NixOS & Observability Notes".into(),
            filename: "homelab_nixos.md".into(),
            source_type: "markdown".into(),
            content: "Operated a 4-node NixOS and Debian bare-metal cluster with Ansible playbooks, WireGuard mesh networking, Prometheus exporters, and automated SQLite WAL snapshots synced via ChaCha20-Poly1305 encrypted backups.".into(),
            word_count: 27,
            tags: vec!["linux".into(), "ansible".into(), "security".into()],
            created_at: now.clone(),
            updated_at: now,
        };
        for doc in [&ref_1, &ref_2] {
            db.upsert_reference_doc(doc)?;
            self.mirror_reference_doc(doc)?;
        }
        Ok(())
    }

    pub fn load_master_resume(&self) -> Result<MasterResume> {
        let path = self.paths.master_resume_path();
        if !path.exists() {
            return Err(ForgeError::NotFound(format!(
                "master_resume.yaml not found at {}",
                path.display()
            )));
        }
        let raw = fs::read_to_string(&path)?;
        MasterResume::from_yaml_str(&raw)
    }

    pub fn save_master_resume(&self, resume: &MasterResume) -> Result<()> {
        self.paths.ensure_dirs()?;
        let yaml = resume.to_yaml_string()?;
        atomic_write(&self.paths.master_resume_path(), yaml.as_bytes())
    }

    pub fn load_user_bio(&self) -> Result<UserBio> {
        let path = self.paths.user_bio_path();
        if !path.exists() {
            return Ok(UserBio::default());
        }
        let raw = fs::read_to_string(&path)?;
        Ok(UserBio::from_markdown(&raw))
    }

    pub fn save_user_bio(&self, markdown: &str) -> Result<UserBio> {
        self.paths.ensure_dirs()?;
        atomic_write(&self.paths.user_bio_path(), markdown.as_bytes())?;
        Ok(UserBio::from_markdown(markdown))
    }

    pub fn mirror_reference_doc(&self, doc: &ReferenceDoc) -> Result<PathBuf> {
        self.paths.ensure_dirs()?;
        let safe_name = sanitize_filename(&doc.filename);
        let target = self.paths.refs_dir.join(format!("{}_{}", doc.id, safe_name));
        atomic_write(&target, doc.content.as_bytes())?;
        Ok(target)
    }

    pub fn delete_mirrored_reference_doc(&self, doc: &ReferenceDoc) -> Result<()> {
        let safe_name = sanitize_filename(&doc.filename);
        let target = self.paths.refs_dir.join(format!("{}_{}", doc.id, safe_name));
        if target.exists() {
            fs::remove_file(target)?;
        }
        Ok(())
    }

    /// Populate sample Vault files if none exist yet (used by unit/integration tests).
    pub fn ensure_sample_vault(&self) -> Result<bool> {
        self.paths.ensure_dirs()?;
        let mut created = false;
        if !self.paths.master_resume_path().exists() {
            let sample = sample_master_resume();
            self.save_master_resume(&sample)?;
            created = true;
        }
        if !self.paths.user_bio_path().exists() {
            self.save_user_bio(SAMPLE_USER_BIO)?;
            created = true;
        }
        Ok(created)
    }
}

pub fn atomic_write(path: &Path, bytes: &[u8]) -> Result<()> {
    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent)?;
    }
    let tmp = path.with_extension("tmp");
    fs::write(&tmp, bytes)?;
    if path.exists() {
        fs::remove_file(path)?;
    }
    fs::rename(&tmp, path)?;
    Ok(())
}

pub fn sanitize_filename(input: &str) -> String {
    let cleaned: String = input
        .chars()
        .map(|c| match c {
            'a'..='z' | 'A'..='Z' | '0'..='9' | '-' | '_' | '.' => c,
            _ => '_',
        })
        .collect();
    let trimmed = cleaned.trim_matches('_');
    if trimmed.is_empty() {
        "document.md".to_string()
    } else {
        trimmed.to_string()
    }
}

pub fn sample_master_resume() -> MasterResume {
    MasterResume {
        basics: Basics {
            name: "Jordan Mercer".into(),
            first_name: Some("Jordan".into()),
            middle_name: None,
            last_name: Some("Mercer".into()),
            headline: Some("Systems & Platform Engineer".into()),
            email: Some("jordan.mercer@example.com".into()),
            phone: Some("(555) 234-8910".into()),
            location: Some("Austin, TX".into()),
            linkedin: Some("linkedin.com/in/jmercer".into()),
            github: Some("github.com/jmercer".into()),
            website: None,
            work_authorization: None,
            clearance: None,
            summary: Some(
                "Systems engineer with 5 years building Rust services, Linux automation, and local-first developer tools."
                    .into(),
            ),
        },
        experience: vec![
            ExperienceEntry {
                id: "exp_01".into(),
                company: "Northstar Telemetry".into(),
                title: "Senior Systems Engineer".into(),
                location: Some("Austin, TX".into()),
                employment_type: Some("Full-time".into()),
                start_date: "Mar 2023".into(),
                end_date: Some("Present".into()),
                is_current: true,
                bullets: vec![
                    BulletItem {
                        id: "exp_01_b1".into(),
                        text: "Built a Rust log ingestion daemon processing 45,000 events/sec with 38% lower memory usage than the legacy Python collector.".into(),
                        tags: vec!["rust".into(), "performance".into(), "linux".into()],
                    },
                    BulletItem {
                        id: "exp_01_b2".into(),
                        text: "Automated bare-metal NixOS and Debian node provisioning with Ansible, cutting cluster setup time from 4 hours to 22 minutes.".into(),
                        tags: vec!["linux".into(), "ansible".into(), "automation".into()],
                    },
                    BulletItem {
                        id: "exp_01_b3".into(),
                        text: "Migrated 14 internal SQLite and PostgreSQL analytics pipelines to WAL-mode schema migrations with zero downtime.".into(),
                        tags: vec!["sqlite".into(), "postgresql".into(), "migrations".into()],
                    },
                ],
            },
            ExperienceEntry {
                id: "exp_02".into(),
                company: "Redwood Cloud Systems".into(),
                title: "Infrastructure Engineer".into(),
                location: Some("Remote".into()),
                employment_type: Some("Full-time".into()),
                start_date: "Jun 2020".into(),
                end_date: Some("Feb 2023".into()),
                is_current: false,
                bullets: vec![
                    BulletItem {
                        id: "exp_02_b1".into(),
                        text: "Configured Prometheus, Alertmanager, and Grafana dashboards across 120 Linux VMs, reducing mean time to detect incidents by 35%.".into(),
                        tags: vec!["monitoring".into(), "linux".into(), "prometheus".into()],
                    },
                    BulletItem {
                        id: "exp_02_b2".into(),
                        text: "Wrote Go and Bash CLI tooling to rotate TLS certificates and audit SSH access across 6 production VPCs.".into(),
                        tags: vec!["go".into(), "security".into(), "bash".into()],
                    },
                ],
            },
        ],
        projects: vec![ProjectEntry {
            id: "proj_01".into(),
            name: "LocalVault Backup CLI".into(),
            subtitle_or_role: Some("Creator & Maintainer".into()),
            url: Some("https://github.com/jmercer/localvault".into()),
            technologies: vec!["Rust".into(), "SQLite".into(), "ChaCha20-Poly1305".into()],
            start_date: Some("2024".into()),
            end_date: Some("Present".into()),
            bullets: vec![BulletItem {
                id: "proj_01_b1".into(),
                text: "Built an encrypted incremental backup CLI in Rust supporting 50 GB snapshots with deduplicated SQLite manifests.".into(),
                tags: vec!["rust".into(), "sqlite".into(), "security".into()],
            }],
        }],
        education: vec![EducationEntry {
            id: "edu_01".into(),
            institution: "University of Texas at Austin".into(),
            degree: "B.S.".into(),
            field: Some("Computer Science".into()),
            location: Some("Austin, TX".into()),
            start_date: Some("2016".into()),
            end_date: Some("May 2020".into()),
            gpa: Some("3.75".into()),
            honors_or_coursework: vec!["Operating Systems".into(), "Distributed Systems".into()],
        }],
        certifications: vec![CertificationEntry {
            id: "cert_01".into(),
            name: "CompTIA Linux+".into(),
            issuer: Some("CompTIA".into()),
            date: Some("Aug 2022".into()),
            expiry_date: None,
            credential_id: Some("XK0-005".into()),
            status: Some("Active".into()),
        }],
        skills: vec![
            SkillCategory {
                id: "skill_01".into(),
                category: "Languages".into(),
                items: vec!["Rust".into(), "Go".into(), "Python".into(), "Bash".into(), "SQL".into()],
            },
            SkillCategory {
                id: "skill_02".into(),
                category: "Infrastructure & Data".into(),
                items: vec![
                    "Linux".into(),
                    "SQLite".into(),
                    "PostgreSQL".into(),
                    "Ansible".into(),
                    "Prometheus".into(),
                    "Grafana".into(),
                    "Docker".into(),
                    "Git".into(),
                ],
            },
        ],
        awards: vec![],
        leadership_and_volunteer: vec![],
        publications: vec![],
        languages: vec![],
    }
}

pub const SAMPLE_USER_BIO: &str = r#"# User Bio & Career Focus

Systems and platform engineer focused on local-first Rust tooling, Linux infrastructure automation, and reliable data pipelines.

## Target Roles
- Senior Systems Engineer
- Platform / Infrastructure Engineer
- Rust Backend Engineer

## Writing Style Samples
- Built a Rust log ingestion daemon that handles 45k events/sec while cutting collector memory by 38%.
- Automated node provisioning with Ansible so spinning up a cluster takes 22 minutes instead of half a day.
- I prefer direct technical explanations backed by concrete numbers and system boundaries, without buzzwords.
"#;

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn sample_vault_roundtrips_yaml_and_extracts_style_samples() {
        let dir = tempfile::tempdir().unwrap();
        let paths = AppPaths::from_roots(&dir.path().join("app"), &dir.path().join("hist"));
        let store = VaultStore::new(paths);
        assert!(store.ensure_sample_vault().unwrap());
        assert!(!store.ensure_sample_vault().unwrap());

        let loaded = store.load_master_resume().unwrap();
        assert_eq!(loaded.basics.display_name(), "Jordan Mercer");
        assert!(loaded.source_text_map().contains_key("exp_01_b1"));
        assert!(loaded.source_text_map().contains_key("sum_01"));

        let bio = store.load_user_bio().unwrap();
        assert_eq!(bio.style_samples.len(), 3);
        assert!(bio.style_samples[0].contains("45k events/sec"));
    }

    #[test]
    fn duplicate_ids_are_rejected() {
        let mut r = sample_master_resume();
        r.projects[0].id = "exp_01".into();
        let err = r.validate_ids().unwrap_err();
        assert!(err.to_string().contains("duplicate vault entity ID"));
    }

    #[test]
    fn flexible_dates_and_name_collapse_work_cleanly() {
        let b = Basics {
            name: String::new(),
            first_name: Some("  Alex ".into()),
            middle_name: Some("  ".into()),
            last_name: Some(" Rivera ".into()),
            ..Default::default()
        };
        assert_eq!(b.display_name(), "Alex Rivera");

        assert_eq!(
            format_date_range(Some("May 2024"), None, true).as_deref(),
            Some("May 2024 – Present")
        );
        assert_eq!(
            format_date_range(None, Some("Expected Dec 2026"), false).as_deref(),
            Some("Expected Dec 2026")
        );
        assert_eq!(
            format_date_range(Some("2025"), None, false).as_deref(),
            Some("2025")
        );
    }
}
