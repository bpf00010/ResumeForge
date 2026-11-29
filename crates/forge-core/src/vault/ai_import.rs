use std::path::Path;

use serde::{Deserialize, Deserializer, Serialize};

use crate::error::{ForgeError, Result};
use crate::llm::tolerant::{
    FlexibleBullet, FlexibleSkills, deserialize_flexible_bool, deserialize_flexible_bullets,
    deserialize_lenient_string, deserialize_null_default, deserialize_opt_string,
    deserialize_string_or_vec,
};
use crate::llm::{CompletionRequest, LlmProvider, complete_json_with_diagnostics};
use crate::vault::{
    AwardEntry, Basics, CertificationEntry, EducationEntry, ExperienceEntry, LanguageEntry,
    MasterResume, ProjectEntry, PublicationEntry, UserBio, VolunteerEntry, assign_canonical_ids,
    detect_placeholders,
};

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct VaultClarificationQuestion {
    #[serde(default, deserialize_with = "deserialize_lenient_string")]
    pub id: String,
    #[serde(default, deserialize_with = "deserialize_lenient_string")]
    pub field_path: String,
    #[serde(default, deserialize_with = "deserialize_lenient_string")]
    pub question: String,
    #[serde(default, deserialize_with = "deserialize_opt_string")]
    pub context: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct VaultClarificationAnswer {
    pub id: String,
    pub question: String,
    #[serde(default, deserialize_with = "deserialize_lenient_string")]
    pub answer: String,
    #[serde(default, deserialize_with = "deserialize_flexible_bool")]
    pub skipped: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct VaultExtractionDraft {
    pub master_resume: MasterResume,
    #[serde(default)]
    pub user_bio_markdown: String,
    #[serde(default)]
    pub clarification_questions: Vec<VaultClarificationQuestion>,
}

/// Forgiving LLM-only DTO for `Basics` — treats every missing or `null` field as default.
#[derive(Debug, Clone, Default, Deserialize)]
pub struct RawBasicsDto {
    #[serde(default, alias = "full_name", deserialize_with = "deserialize_lenient_string")]
    pub name: String,
    #[serde(default, deserialize_with = "deserialize_opt_string")]
    pub first_name: Option<String>,
    #[serde(default, deserialize_with = "deserialize_opt_string")]
    pub middle_name: Option<String>,
    #[serde(default, deserialize_with = "deserialize_opt_string")]
    pub last_name: Option<String>,
    #[serde(default, deserialize_with = "deserialize_opt_string")]
    pub headline: Option<String>,
    #[serde(default, deserialize_with = "deserialize_opt_string")]
    pub email: Option<String>,
    #[serde(default, deserialize_with = "deserialize_opt_string")]
    pub phone: Option<String>,
    #[serde(default, deserialize_with = "deserialize_opt_string")]
    pub location: Option<String>,
    #[serde(default, deserialize_with = "deserialize_opt_string")]
    pub linkedin: Option<String>,
    #[serde(default, deserialize_with = "deserialize_opt_string")]
    pub github: Option<String>,
    #[serde(default, deserialize_with = "deserialize_opt_string")]
    pub website: Option<String>,
    #[serde(default, deserialize_with = "deserialize_opt_string")]
    pub work_authorization: Option<String>,
    #[serde(default, deserialize_with = "deserialize_opt_string")]
    pub clearance: Option<String>,
    #[serde(default, deserialize_with = "deserialize_opt_string")]
    pub summary: Option<String>,
}

#[derive(Debug, Clone, Default, Deserialize)]
pub struct RawExperienceDto {
    #[serde(default, deserialize_with = "deserialize_opt_string")]
    pub id: Option<String>,
    #[serde(default, deserialize_with = "deserialize_lenient_string")]
    pub company: String,
    #[serde(default, alias = "role", deserialize_with = "deserialize_lenient_string")]
    pub title: String,
    #[serde(default, deserialize_with = "deserialize_opt_string")]
    pub location: Option<String>,
    #[serde(default, deserialize_with = "deserialize_opt_string")]
    pub employment_type: Option<String>,
    #[serde(default, deserialize_with = "deserialize_lenient_string")]
    pub start_date: String,
    #[serde(default, deserialize_with = "deserialize_opt_string")]
    pub end_date: Option<String>,
    #[serde(default, deserialize_with = "deserialize_flexible_bool")]
    pub is_current: bool,
    #[serde(default, deserialize_with = "deserialize_flexible_bullets")]
    pub bullets: Vec<FlexibleBullet>,
}

#[derive(Debug, Clone, Default, Deserialize)]
pub struct RawProjectDto {
    #[serde(default, deserialize_with = "deserialize_opt_string")]
    pub id: Option<String>,
    #[serde(default, alias = "title", deserialize_with = "deserialize_lenient_string")]
    pub name: String,
    #[serde(default, deserialize_with = "deserialize_opt_string")]
    pub subtitle_or_role: Option<String>,
    #[serde(default, deserialize_with = "deserialize_opt_string")]
    pub url: Option<String>,
    #[serde(
        default,
        alias = "tech_stack",
        alias = "stack",
        deserialize_with = "deserialize_string_or_vec"
    )]
    pub technologies: Vec<String>,
    #[serde(default, deserialize_with = "deserialize_opt_string")]
    pub start_date: Option<String>,
    #[serde(default, deserialize_with = "deserialize_opt_string")]
    pub end_date: Option<String>,
    #[serde(default, deserialize_with = "deserialize_flexible_bullets")]
    pub bullets: Vec<FlexibleBullet>,
}

#[derive(Debug, Clone, Default, Deserialize)]
pub struct RawEducationDto {
    #[serde(default, deserialize_with = "deserialize_opt_string")]
    pub id: Option<String>,
    #[serde(default, alias = "school", deserialize_with = "deserialize_lenient_string")]
    pub institution: String,
    #[serde(default, deserialize_with = "deserialize_lenient_string")]
    pub degree: String,
    #[serde(default, alias = "field_of_study", deserialize_with = "deserialize_opt_string")]
    pub field: Option<String>,
    #[serde(default, deserialize_with = "deserialize_opt_string")]
    pub location: Option<String>,
    #[serde(default, deserialize_with = "deserialize_opt_string")]
    pub start_date: Option<String>,
    #[serde(default, alias = "graduation_date", deserialize_with = "deserialize_opt_string")]
    pub end_date: Option<String>,
    #[serde(default, deserialize_with = "deserialize_opt_string")]
    pub gpa: Option<String>,
    #[serde(
        default,
        alias = "honors",
        alias = "coursework",
        deserialize_with = "deserialize_string_or_vec"
    )]
    pub honors_or_coursework: Vec<String>,
}

#[derive(Debug, Clone, Default, Deserialize)]
pub struct RawCertificationDto {
    #[serde(default, deserialize_with = "deserialize_opt_string")]
    pub id: Option<String>,
    #[serde(default, deserialize_with = "deserialize_lenient_string")]
    pub name: String,
    #[serde(default, deserialize_with = "deserialize_opt_string")]
    pub issuer: Option<String>,
    #[serde(default, alias = "issue_date", deserialize_with = "deserialize_opt_string")]
    pub date: Option<String>,
    #[serde(default, deserialize_with = "deserialize_opt_string")]
    pub expiry_date: Option<String>,
    #[serde(
        default,
        alias = "credential_code",
        alias = "code",
        deserialize_with = "deserialize_opt_string"
    )]
    pub credential_id: Option<String>,
    #[serde(default, deserialize_with = "deserialize_opt_string")]
    pub status: Option<String>,
}

#[derive(Debug, Clone, Default, Deserialize)]
pub struct RawAwardDto {
    #[serde(default, deserialize_with = "deserialize_opt_string")]
    pub id: Option<String>,
    #[serde(default, alias = "name", deserialize_with = "deserialize_lenient_string")]
    pub title: String,
    #[serde(default, deserialize_with = "deserialize_opt_string")]
    pub issuer: Option<String>,
    #[serde(default, deserialize_with = "deserialize_opt_string")]
    pub date: Option<String>,
    #[serde(default, deserialize_with = "deserialize_opt_string")]
    pub description: Option<String>,
}

#[derive(Debug, Clone, Default, Deserialize)]
pub struct RawVolunteerDto {
    #[serde(default, deserialize_with = "deserialize_opt_string")]
    pub id: Option<String>,
    #[serde(default, alias = "org", deserialize_with = "deserialize_lenient_string")]
    pub organization: String,
    #[serde(default, alias = "title", deserialize_with = "deserialize_lenient_string")]
    pub role: String,
    #[serde(default, deserialize_with = "deserialize_opt_string")]
    pub location: Option<String>,
    #[serde(default, deserialize_with = "deserialize_opt_string")]
    pub start_date: Option<String>,
    #[serde(default, deserialize_with = "deserialize_opt_string")]
    pub end_date: Option<String>,
    #[serde(default, deserialize_with = "deserialize_flexible_bullets")]
    pub bullets: Vec<FlexibleBullet>,
}

#[derive(Debug, Clone, Default, Deserialize)]
pub struct RawPublicationDto {
    #[serde(default, deserialize_with = "deserialize_opt_string")]
    pub id: Option<String>,
    #[serde(default, deserialize_with = "deserialize_lenient_string")]
    pub title: String,
    #[serde(default, deserialize_with = "deserialize_opt_string")]
    pub venue: Option<String>,
    #[serde(default, deserialize_with = "deserialize_opt_string")]
    pub date: Option<String>,
    #[serde(default, deserialize_with = "deserialize_opt_string")]
    pub url: Option<String>,
    #[serde(default, deserialize_with = "deserialize_opt_string")]
    pub authors: Option<String>,
}

#[derive(Debug, Clone, Default, Deserialize)]
pub struct RawLanguageDto {
    #[serde(default, deserialize_with = "deserialize_opt_string")]
    pub id: Option<String>,
    #[serde(default, alias = "name", deserialize_with = "deserialize_lenient_string")]
    pub language: String,
    #[serde(default, alias = "level", deserialize_with = "deserialize_opt_string")]
    pub proficiency: Option<String>,
}

/// Dedicated forgiving LLM extraction DTO — NEVER requires LLM-invented internal IDs and accepts
/// `null`, string-or-vec scalars, plain string bullets, and any skill shape cleanly.
#[derive(Debug, Clone, Default, Deserialize)]
pub struct RawResumeDto {
    #[serde(default, deserialize_with = "deserialize_null_default")]
    pub basics: RawBasicsDto,
    #[serde(default, deserialize_with = "deserialize_null_default")]
    pub experience: Vec<RawExperienceDto>,
    #[serde(default, deserialize_with = "deserialize_null_default")]
    pub projects: Vec<RawProjectDto>,
    #[serde(default, deserialize_with = "deserialize_null_default")]
    pub education: Vec<RawEducationDto>,
    #[serde(default, deserialize_with = "deserialize_null_default")]
    pub certifications: Vec<RawCertificationDto>,
    #[serde(default, deserialize_with = "deserialize_null_default")]
    pub skills: FlexibleSkills,
    #[serde(default, deserialize_with = "deserialize_null_default")]
    pub awards: Vec<RawAwardDto>,
    #[serde(
        default,
        alias = "volunteer",
        alias = "leadership",
        deserialize_with = "deserialize_null_default"
    )]
    pub leadership_and_volunteer: Vec<RawVolunteerDto>,
    #[serde(default, deserialize_with = "deserialize_null_default")]
    pub publications: Vec<RawPublicationDto>,
    #[serde(default, deserialize_with = "deserialize_null_default")]
    pub languages: Vec<RawLanguageDto>,
}

impl RawResumeDto {
    /// Deterministic conversion from forgiving LLM DTO into validated strict `MasterResume`.
    /// Generates all immutable IDs, strips blank entries, and rejects placeholder strings.
    pub fn into_master_resume(self) -> Result<MasterResume> {
        let mut basics = Basics {
            name: self.basics.name.trim().to_string(),
            first_name: self.basics.first_name,
            middle_name: self.basics.middle_name,
            last_name: self.basics.last_name,
            headline: self.basics.headline,
            email: self.basics.email,
            phone: self.basics.phone,
            location: self.basics.location,
            linkedin: self.basics.linkedin,
            github: self.basics.github,
            website: self.basics.website,
            work_authorization: self.basics.work_authorization,
            clearance: self.basics.clearance,
            summary: self.basics.summary,
        };
        basics.name = basics.display_name();

        let experience: Vec<ExperienceEntry> = self
            .experience
            .into_iter()
            .enumerate()
            .filter_map(|(i, e)| {
                let exp_id = format!("exp_{:02}", i + 1);
                let bullets = e
                    .bullets
                    .into_iter()
                    .enumerate()
                    .filter_map(|(bi, b)| b.into_bullet_item(format!("{exp_id}_b{}", bi + 1)))
                    .collect::<Vec<_>>();
                let company = e.company.trim().to_string();
                let title = e.title.trim().to_string();
                if company.is_empty() && title.is_empty() && bullets.is_empty() {
                    return None;
                }
                let is_current = e.is_current
                    || e.end_date
                        .as_deref()
                        .is_some_and(|d| d.eq_ignore_ascii_case("present") || d.eq_ignore_ascii_case("current"));
                Some(ExperienceEntry {
                    id: exp_id,
                    company,
                    title,
                    location: e.location,
                    employment_type: e.employment_type,
                    start_date: e.start_date.trim().to_string(),
                    end_date: e.end_date,
                    is_current,
                    bullets,
                })
            })
            .collect();

        let projects: Vec<ProjectEntry> = self
            .projects
            .into_iter()
            .enumerate()
            .filter_map(|(i, p)| {
                let proj_id = format!("proj_{:02}", i + 1);
                let bullets = p
                    .bullets
                    .into_iter()
                    .enumerate()
                    .filter_map(|(bi, b)| b.into_bullet_item(format!("{proj_id}_b{}", bi + 1)))
                    .collect::<Vec<_>>();
                let name = p.name.trim().to_string();
                if name.is_empty() && bullets.is_empty() && p.technologies.is_empty() {
                    return None;
                }
                Some(ProjectEntry {
                    id: proj_id,
                    name,
                    subtitle_or_role: p.subtitle_or_role,
                    url: p.url,
                    technologies: p.technologies,
                    start_date: p.start_date,
                    end_date: p.end_date,
                    bullets,
                })
            })
            .collect();

        let education: Vec<EducationEntry> = self
            .education
            .into_iter()
            .enumerate()
            .filter_map(|(i, ed)| {
                let inst = ed.institution.trim().to_string();
                let deg = ed.degree.trim().to_string();
                if inst.is_empty() && deg.is_empty() && ed.field.is_none() {
                    return None;
                }
                Some(EducationEntry {
                    id: format!("edu_{:02}", i + 1),
                    institution: inst,
                    degree: deg,
                    field: ed.field,
                    location: ed.location,
                    start_date: ed.start_date,
                    end_date: ed.end_date,
                    gpa: ed.gpa,
                    honors_or_coursework: ed.honors_or_coursework,
                })
            })
            .collect();

        let certifications: Vec<CertificationEntry> = self
            .certifications
            .into_iter()
            .enumerate()
            .filter_map(|(i, c)| {
                let name = c.name.trim().to_string();
                if name.is_empty() {
                    return None;
                }
                Some(CertificationEntry {
                    id: format!("cert_{:02}", i + 1),
                    name,
                    issuer: c.issuer,
                    date: c.date,
                    expiry_date: c.expiry_date,
                    credential_id: c.credential_id,
                    status: c.status,
                })
            })
            .collect();

        let skills = self.skills.into_skill_categories();

        let awards: Vec<AwardEntry> = self
            .awards
            .into_iter()
            .enumerate()
            .filter_map(|(i, a)| {
                let title = a.title.trim().to_string();
                if title.is_empty() {
                    return None;
                }
                Some(AwardEntry {
                    id: format!("award_{:02}", i + 1),
                    title,
                    issuer: a.issuer,
                    date: a.date,
                    description: a.description,
                })
            })
            .collect();

        let leadership_and_volunteer: Vec<VolunteerEntry> = self
            .leadership_and_volunteer
            .into_iter()
            .enumerate()
            .filter_map(|(i, v)| {
                let vol_id = format!("vol_{:02}", i + 1);
                let bullets = v
                    .bullets
                    .into_iter()
                    .enumerate()
                    .filter_map(|(bi, b)| b.into_bullet_item(format!("{vol_id}_b{}", bi + 1)))
                    .collect::<Vec<_>>();
                let organization = v.organization.trim().to_string();
                let role = v.role.trim().to_string();
                if organization.is_empty() && role.is_empty() && bullets.is_empty() {
                    return None;
                }
                Some(VolunteerEntry {
                    id: vol_id,
                    organization,
                    role,
                    location: v.location,
                    start_date: v.start_date,
                    end_date: v.end_date,
                    bullets,
                })
            })
            .collect();

        let publications: Vec<PublicationEntry> = self
            .publications
            .into_iter()
            .enumerate()
            .filter_map(|(i, p)| {
                let title = p.title.trim().to_string();
                if title.is_empty() {
                    return None;
                }
                Some(PublicationEntry {
                    id: format!("pub_{:02}", i + 1),
                    title,
                    venue: p.venue,
                    date: p.date,
                    url: p.url,
                    authors: p.authors,
                })
            })
            .collect();

        let languages: Vec<LanguageEntry> = self
            .languages
            .into_iter()
            .enumerate()
            .filter_map(|(i, l)| {
                let lang = l.language.trim().to_string();
                if lang.is_empty() {
                    return None;
                }
                Some(LanguageEntry {
                    id: format!("lang_{:02}", i + 1),
                    language: lang,
                    proficiency: l.proficiency,
                })
            })
            .collect();

        let mut master = MasterResume {
            basics,
            experience,
            projects,
            education,
            certifications,
            skills,
            awards,
            leadership_and_volunteer,
            publications,
            languages,
        };

        let placeholders = detect_placeholders(&master);
        if !placeholders.is_empty() {
            return Err(ForgeError::Validation(format!(
                "LLM extraction emitted forbidden placeholder(s): {}",
                placeholders.join("; ")
            )));
        }

        assign_canonical_ids(&mut master);
        master.validate_ids()?;
        Ok(master)
    }
}

/// Top-level tolerant Vault extraction envelope accepting BOTH wrapped
/// `{ "master_resume": { ... }, "user_bio_markdown"|"user_bio_draft": "...", "clarification_questions": [...] }`
/// AND accidentally unwrapped `{ "basics": { ... }, "experience": [...] }` payloads.
#[derive(Debug, Clone)]
pub struct VaultExtractionResponse {
    pub master_resume: RawResumeDto,
    pub user_bio_markdown: String,
    pub clarification_questions: Vec<VaultClarificationQuestion>,
}

impl<'de> Deserialize<'de> for VaultExtractionResponse {
    fn deserialize<D>(deserializer: D) -> std::result::Result<Self, D::Error>
    where
        D: Deserializer<'de>,
    {
        #[derive(Deserialize)]
        struct Wrapped {
            master_resume: RawResumeDto,
            #[serde(
                default,
                alias = "user_bio_draft",
                alias = "bio",
                deserialize_with = "deserialize_lenient_string"
            )]
            user_bio_markdown: String,
            #[serde(default, deserialize_with = "deserialize_null_default")]
            clarification_questions: Vec<VaultClarificationQuestion>,
        }

        let val = serde_json::Value::deserialize(deserializer)?;
        if let serde_json::Value::Object(ref map) = val
            && map.contains_key("master_resume")
        {
            let wrapped: Wrapped =
                serde_json::from_value(val).map_err(serde::de::Error::custom)?;
            return Ok(Self {
                master_resume: wrapped.master_resume,
                user_bio_markdown: wrapped.user_bio_markdown,
                clarification_questions: wrapped.clarification_questions,
            });
        }

        // Unwrapped fallback: model emitted RawResumeDto keys at top level directly.
        #[derive(Deserialize)]
        struct UnwrappedExtra {
            #[serde(
                default,
                alias = "user_bio_markdown",
                alias = "user_bio_draft",
                alias = "bio",
                deserialize_with = "deserialize_lenient_string"
            )]
            user_bio: String,
            #[serde(default, deserialize_with = "deserialize_null_default")]
            clarification_questions: Vec<VaultClarificationQuestion>,
        }

        let extra: UnwrappedExtra =
            serde_json::from_value(val.clone()).map_err(serde::de::Error::custom)?;
        let raw_resume: RawResumeDto =
            serde_json::from_value(val).map_err(serde::de::Error::custom)?;
        Ok(Self {
            master_resume: raw_resume,
            user_bio_markdown: extra.user_bio,
            clarification_questions: extra.clarification_questions,
        })
    }
}

#[derive(Debug, Clone, Serialize)]
struct FinalizeMergeSerializePayload {
    master_resume: MasterResume,
    user_bio_markdown: String,
}

const EXTRACT_SYSTEM_PROMPT: &str = r#"You are a precise resume parser and structured Vault builder.
Extract EVERY verified detail from the user's resume text (and optional extra notes) into the JSON schema.

CRITICAL RULES:
1. ZERO FABRICATION & ZERO PLACEHOLDERS:
   - Copy companies, titles, locations, schools, degrees, certification names/codes, skills, and bullets verbatim.
   - Preserve exact human-readable dates as written (e.g. "May 2024", "Expected Dec 2026", "Summer 2025", "Present", "2024"). NEVER coerce dates into "YYYY-MM" or invent missing dates.
   - NEVER emit placeholder strings like "Imported Role", "Verify Company", "Verify Title", or "YYYY-MM". If a field is genuinely missing or ambiguous in the source text, leave it null or empty string "".
2. COMPLETE SCHEMA COVERAGE:
   - Populate `basics` (name, headline, email, phone, location, linkedin, github, website, work_authorization, clearance, summary), `experience` (company, title, location, start_date, end_date, is_current, bullets), `projects`, `education` (including `honors_or_coursework`), `certifications` (including `credential_id` exam codes and `status`), `skills`, plus optional `awards`, `leadership_and_volunteer`, `publications`, and `languages`.
3. SMART CLARIFICATION QUESTIONS (max 8):
   - Only ask practical follow-up questions for real gaps (e.g. missing employment dates, expected graduation date, city/state, LinkedIn/GitHub URL, exam codes/cert status, rough scale/metrics for key bullets, or target role focus for `user_bio_markdown`).
4. DRAFT `user_bio_markdown`:
   - Draft a clean Markdown bio including `# User Bio & Career Focus`, `## Target Roles`, and `## Writing Style Samples` containing 2-4 verbatim bullets/sentences reflecting the author's natural tone."#;

const MERGE_SYSTEM_PROMPT: &str = r#"You are a precise structured resume merger.
Merge the user's verified clarification answers into the draft `master_resume` and `user_bio_markdown`.
RULES:
1. Preserve all existing extracted fields verbatim unless directly updated by a user answer.
2. Never invent dates, metrics, skills, employers, or placeholders.
3. Keep all human-readable dates intact (e.g. "Expected Dec 2026", "May 2024", "Present").
4. Return JSON with keys: `master_resume` and `user_bio_markdown`."#;

const VAULT_EXTRACT_SCHEMA_HINT: &str = "{ master_resume: { basics, experience: [{ company, title, start_date, end_date, is_current, bullets: [...] }], projects, education, certifications, skills }, user_bio_markdown, clarification_questions: [{ id, field_path, question, context }] }";
const VAULT_MERGE_SCHEMA_HINT: &str = "{ master_resume: { basics, experience, projects, education, certifications, skills, ... }, user_bio_markdown }";

/// Step 1: Extract structured `MasterResume`, draft `user_bio.md`, and 0-8 gap questions via LLM.
pub async fn extract_vault_with_llm(
    provider: &dyn LlmProvider,
    model: &str,
    raw_resume_text: &str,
    extra_notes: Option<&str>,
    existing_vault: Option<&MasterResume>,
) -> Result<VaultExtractionDraft> {
    extract_vault_with_llm_and_log(
        provider,
        model,
        raw_resume_text,
        extra_notes,
        existing_vault,
        None,
    )
    .await
}

pub async fn extract_vault_with_llm_and_log(
    provider: &dyn LlmProvider,
    model: &str,
    raw_resume_text: &str,
    extra_notes: Option<&str>,
    existing_vault: Option<&MasterResume>,
    error_log_path: Option<&Path>,
) -> Result<VaultExtractionDraft> {
    let mut user_prompt = format!("=== SOURCE RESUME TEXT ===\n{raw_resume_text}\n");
    if let Some(notes) = extra_notes
        && !notes.trim().is_empty()
    {
        user_prompt.push_str(&format!("\n=== EXTRA NOTES / CERTIFICATIONS ===\n{notes}\n"));
    }
    if let Some(existing) = existing_vault {
        let yaml = serde_yaml::to_string(existing).unwrap_or_default();
        user_prompt.push_str(&format!(
            "\n=== EXISTING VAULT (merge/preserve verified items, add new items cleanly) ===\n{yaml}\n"
        ));
    }
    user_prompt.push_str(
        "\nReturn a single JSON object with keys: `master_resume`, `user_bio_markdown`, and `clarification_questions` (array of {id, field_path, question, context}, max 8 items).",
    );

    let parsed: VaultExtractionResponse = complete_json_with_diagnostics(
        provider,
        &CompletionRequest {
            model: model.to_string(),
            system_prompt: EXTRACT_SYSTEM_PROMPT.to_string(),
            user_prompt,
            temperature: Some(0.1),
            max_tokens: Some(4500),
            json_schema: None,
            schema_name: Some("vault_extraction_draft".into()),
        },
        "vault_ai_extract",
        VAULT_EXTRACT_SCHEMA_HINT,
        error_log_path,
    )
    .await?;

    let master_resume = parsed.master_resume.into_master_resume()?;
    let mut questions: Vec<VaultClarificationQuestion> = parsed
        .clarification_questions
        .into_iter()
        .filter(|q| !q.question.trim().is_empty())
        .enumerate()
        .map(|(i, mut q)| {
            if q.id.trim().is_empty() {
                q.id = format!("vq_{:02}", i + 1);
            }
            q.question = q.question.trim().to_string();
            q
        })
        .collect();
    if questions.len() > 8 {
        questions.truncate(8);
    }

    let user_bio_markdown = if parsed.user_bio_markdown.trim().is_empty() {
        default_bio_from_resume(&master_resume)
    } else {
        parsed.user_bio_markdown.trim().to_string()
    };

    Ok(VaultExtractionDraft {
        master_resume,
        user_bio_markdown,
        clarification_questions: questions,
    })
}

/// Step 2: Merge user clarification answers into `MasterResume` and `user_bio.md`, assign
/// deterministic immutable IDs, and validate.
pub async fn finalize_vault_with_llm(
    provider: &dyn LlmProvider,
    model: &str,
    draft_resume: MasterResume,
    draft_bio_md: String,
    answers: &[VaultClarificationAnswer],
) -> Result<(MasterResume, UserBio)> {
    finalize_vault_with_llm_and_log(provider, model, draft_resume, draft_bio_md, answers, None)
        .await
}

pub async fn finalize_vault_with_llm_and_log(
    provider: &dyn LlmProvider,
    model: &str,
    mut draft_resume: MasterResume,
    mut draft_bio_md: String,
    answers: &[VaultClarificationAnswer],
    error_log_path: Option<&Path>,
) -> Result<(MasterResume, UserBio)> {
    let non_empty_answers: Vec<&VaultClarificationAnswer> = answers
        .iter()
        .filter(|a| !a.skipped && !a.answer.trim().is_empty())
        .collect();

    if !non_empty_answers.is_empty() {
        let draft_json = serde_json::to_string_pretty(&FinalizeMergeSerializePayload {
            master_resume: draft_resume.clone(),
            user_bio_markdown: draft_bio_md.clone(),
        })?;
        let answers_json = serde_json::to_string_pretty(&non_empty_answers)?;
        let user_prompt = format!(
            "=== CURRENT DRAFT ===\n{draft_json}\n\n=== USER CLARIFICATION ANSWERS ===\n{answers_json}\n\nReturn JSON with `master_resume` and `user_bio_markdown`."
        );

        let merged: VaultExtractionResponse = complete_json_with_diagnostics(
            provider,
            &CompletionRequest {
                model: model.to_string(),
                system_prompt: MERGE_SYSTEM_PROMPT.to_string(),
                user_prompt,
                temperature: Some(0.1),
                max_tokens: Some(4500),
                json_schema: None,
                schema_name: Some("vault_finalize_merge".into()),
            },
            "vault_ai_finalize",
            VAULT_MERGE_SCHEMA_HINT,
            error_log_path,
        )
        .await?;

        draft_resume = merged.master_resume.into_master_resume()?;
        if !merged.user_bio_markdown.trim().is_empty() {
            draft_bio_md = merged.user_bio_markdown.trim().to_string();
        }
    } else {
        assign_canonical_ids(&mut draft_resume);
        draft_resume.validate_ids()?;
    }

    if draft_bio_md.trim().is_empty() {
        draft_bio_md = default_bio_from_resume(&draft_resume);
    }
    let bio = UserBio::from_markdown(&draft_bio_md);
    Ok((draft_resume, bio))
}

fn default_bio_from_resume(resume: &MasterResume) -> String {
    let mut lines = vec!["# User Bio & Career Focus".to_string(), String::new()];
    if let Some(s) = &resume.basics.summary
        && !s.trim().is_empty()
    {
        lines.push(s.trim().to_string());
        lines.push(String::new());
    }
    lines.push("## Writing Style Samples".to_string());
    let mut count = 0usize;
    for exp in &resume.experience {
        for b in &exp.bullets {
            if !b.text.trim().is_empty() && count < 3 {
                lines.push(format!("- {}", b.text.trim()));
                count += 1;
            }
        }
    }
    lines.join("\n")
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::db::Database;
    use crate::llm::MockLlmProvider;
    use crate::render::compile_sample_resume_pdf;
    use crate::settings::PdfRenderOptions;
    use crate::vault::{AppPaths, VaultStore};

    #[tokio::test]
    async fn ai_vault_extraction_and_qa_merge_populates_vault_and_renders_clean_pdf() {
        let extract_json = serde_json::json!({
            "master_resume": {
                "basics": {
                    "first_name": "Taylor",
                    "middle_name": "",
                    "last_name": "Brooks",
                    "headline": "Backend & Security Engineer",
                    "email": "taylor.brooks@example.com",
                    "phone": "512-555-0199",
                    "location": "Austin, TX",
                    "linkedin": "linkedin.com/in/tbrooks",
                    "github": "github.com/tbrooks",
                    "summary": "Backend engineer building C# and Rust services."
                },
                "experience": [{
                    "company": "SignalCore",
                    "title": "Software Engineer",
                    "location": "Austin, TX",
                    "start_date": "May 2024",
                    "end_date": "Present",
                    "is_current": true,
                    "bullets": [{
                        "text": "Built C# and Rust ingestion workers handling $10k/mo cloud spend at 100% schema compliance."
                    }]
                }],
                "projects": [],
                "education": [{
                    "institution": "Texas A&M University",
                    "degree": "B.S.",
                    "field_of_study": "Computer Science",
                    "graduation_date": "Expected Dec 2026",
                    "honors_or_coursework": ["Distributed Systems", "Network Security"]
                }],
                "certifications": [{
                    "name": "CompTIA Security+",
                    "issuer": "CompTIA",
                    "credential_code": "SY0-701",
                    "status": "In Progress"
                }],
                "skills": [{
                    "category": "Languages",
                    "items": ["Rust", "C#", "SQL"]
                }]
            },
            "user_bio_markdown": "# User Bio & Career Focus\n\n## Writing Style Samples\n- Built C# and Rust ingestion workers.\n",
            "clarification_questions": [{
                "id": "vq_01",
                "field_path": "education[0].gpa",
                "question": "Would you like to include your GPA for Texas A&M?",
                "context": "Optional for students/new grads"
            }]
        });

        let merge_json = serde_json::json!({
            "master_resume": {
                "basics": {
                    "name": "Taylor Brooks",
                    "headline": "Backend & Security Engineer",
                    "email": "taylor.brooks@example.com",
                    "phone": "512-555-0199",
                    "location": "Austin, TX",
                    "linkedin": "linkedin.com/in/tbrooks",
                    "github": "github.com/tbrooks",
                    "summary": "Backend engineer building C# and Rust services."
                },
                "experience": [{
                    "company": "SignalCore",
                    "title": "Software Engineer",
                    "location": "Austin, TX",
                    "start_date": "May 2024",
                    "end_date": "Present",
                    "is_current": true,
                    "bullets": [{
                        "text": "Built C# and Rust ingestion workers handling $10k/mo cloud spend at 100% schema compliance."
                    }]
                }],
                "projects": [],
                "education": [{
                    "institution": "Texas A&M University",
                    "degree": "B.S.",
                    "field": "Computer Science",
                    "end_date": "Expected Dec 2026",
                    "gpa": "3.85",
                    "honors_or_coursework": ["Distributed Systems", "Network Security"]
                }],
                "certifications": [{
                    "name": "CompTIA Security+",
                    "issuer": "CompTIA",
                    "credential_id": "SY0-701",
                    "status": "In Progress"
                }],
                "skills": [{
                    "category": "Languages",
                    "items": ["Rust", "C#", "SQL"]
                }]
            },
            "user_bio_markdown": "# User Bio & Career Focus\n\nTargeting backend and security engineering roles.\n\n## Writing Style Samples\n- Built C# and Rust ingestion workers.\n"
        });

        let mock = MockLlmProvider::with_responses(vec![
            extract_json.to_string(),
            merge_json.to_string(),
        ]);

        let draft = extract_vault_with_llm(
            &mock,
            "mock-model",
            "Taylor Brooks\nSignalCore - Software Engineer...",
            None,
            None,
        )
        .await
        .unwrap();

        assert_eq!(draft.master_resume.basics.display_name(), "Taylor Brooks");
        assert_eq!(draft.master_resume.experience[0].id, "exp_01");
        assert_eq!(draft.master_resume.experience[0].bullets[0].id, "exp_01_b1");
        assert_eq!(
            draft.master_resume.education[0].end_date.as_deref(),
            Some("Expected Dec 2026")
        );

        let (final_resume, final_bio) = finalize_vault_with_llm(
            &mock,
            "mock-model",
            draft.master_resume,
            draft.user_bio_markdown,
            &[VaultClarificationAnswer {
                id: "vq_01".into(),
                question: "GPA?".into(),
                answer: "3.85".into(),
                skipped: false,
            }],
        )
        .await
        .unwrap();

        let dir = tempfile::tempdir().unwrap();
        let paths = AppPaths::from_roots(&dir.path().join("app"), &dir.path().join("hist"));
        let store = VaultStore::new(paths.clone());
        let _db = Database::open(&paths.db_path).unwrap();
        store.save_master_resume(&final_resume).unwrap();
        store.save_user_bio(&final_bio.raw_markdown).unwrap();

        let reloaded = store.load_master_resume().unwrap();
        assert_eq!(reloaded.education[0].gpa.as_deref(), Some("3.85"));

        let pdf = compile_sample_resume_pdf(&reloaded, &PdfRenderOptions::default()).unwrap();
        assert!(pdf.bytes.starts_with(b"%PDF-"));
        assert_eq!(pdf.page_count, 1);
        let text = crate::vault::import::extract_pdf_text(&pdf.bytes).unwrap();
        assert!(text.contains("Taylor Brooks"));
        assert!(text.contains("Expected Dec 2026"));
        assert!(text.contains("C#"));
        assert!(!text.contains("source_ids"));
    }
}
