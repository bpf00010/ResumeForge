use serde::{Deserialize, Serialize};

/// A piece of generated text paired with mandatory source provenance IDs.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct GroundedText {
    pub text: String,
    #[serde(default)]
    pub source_ids: Vec<String>,
}

/// Tailored bullet emitted by LLM.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct DraftBullet {
    pub text: String,
    #[serde(default)]
    pub source_ids: Vec<String>,
    #[serde(default)]
    pub primary_source_id: Option<String>,
}

/// Experience selection emitted by LLM. Authoritative employer/title/dates come ONLY from Vault.
/// Optional override fields exist solely to detect and reject LLM entity tampering in Layer 1.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct DraftExperienceSelection {
    pub exp_id: String,
    #[serde(default)]
    pub company_override: Option<String>,
    #[serde(default)]
    pub title_override: Option<String>,
    #[serde(default)]
    pub start_date_override: Option<String>,
    #[serde(default)]
    pub end_date_override: Option<String>,
    #[serde(default)]
    pub bullets: Vec<DraftBullet>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct DraftProjectSelection {
    pub proj_id: String,
    #[serde(default)]
    pub name_override: Option<String>,
    #[serde(default)]
    pub technologies: Vec<String>,
    #[serde(default)]
    pub bullets: Vec<DraftBullet>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct DraftEducationRef {
    pub edu_id: String,
    #[serde(default)]
    pub institution_override: Option<String>,
    #[serde(default)]
    pub degree_override: Option<String>,
    #[serde(default)]
    pub end_date_override: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct DraftCertRef {
    pub cert_id: String,
    #[serde(default)]
    pub name_override: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct DraftSkillItem {
    pub name: String,
    #[serde(default)]
    pub source_ids: Vec<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct DraftSkillCategory {
    pub category: String,
    #[serde(default)]
    pub items: Vec<DraftSkillItem>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct TailoredResumeDraft {
    #[serde(default)]
    pub headline: Option<String>,
    #[serde(default)]
    pub summary: Option<GroundedText>,
    #[serde(default)]
    pub experience: Vec<DraftExperienceSelection>,
    #[serde(default)]
    pub projects: Vec<DraftProjectSelection>,
    #[serde(default)]
    pub education: Vec<DraftEducationRef>,
    #[serde(default)]
    pub certifications: Vec<DraftCertRef>,
    #[serde(default)]
    pub skills: Vec<DraftSkillCategory>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct TailoredCoverLetterDraft {
    pub greeting: String,
    #[serde(default)]
    pub paragraphs: Vec<GroundedText>,
    pub signoff: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct VerifiedBullet {
    pub text: String,
    pub source_ids: Vec<String>,
    pub primary_source_id: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, Default)]
pub struct VerifiedExperience {
    pub id: String,
    pub company: String,
    pub title: String,
    pub location: Option<String>,
    #[serde(default)]
    pub employment_type: Option<String>,
    pub start_date: String,
    pub end_date: Option<String>,
    #[serde(default)]
    pub is_current: bool,
    pub bullets: Vec<VerifiedBullet>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, Default)]
pub struct VerifiedProject {
    pub id: String,
    pub name: String,
    #[serde(default)]
    pub subtitle_or_role: Option<String>,
    pub url: Option<String>,
    pub technologies: Vec<String>,
    #[serde(default)]
    pub start_date: Option<String>,
    #[serde(default)]
    pub end_date: Option<String>,
    pub bullets: Vec<VerifiedBullet>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct VerifiedSkillCategory {
    pub category: String,
    pub items: Vec<String>,
}

/// Assembled resume with immutable entities injected strictly from `MasterResume`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, Default)]
pub struct VerifiedResume {
    pub basics: crate::vault::Basics,
    pub headline: Option<String>,
    pub summary: Option<GroundedText>,
    pub experience: Vec<VerifiedExperience>,
    pub projects: Vec<VerifiedProject>,
    pub education: Vec<crate::vault::EducationEntry>,
    pub certifications: Vec<crate::vault::CertificationEntry>,
    pub skills: Vec<VerifiedSkillCategory>,
    #[serde(default)]
    pub awards: Vec<crate::vault::AwardEntry>,
    #[serde(default)]
    pub leadership_and_volunteer: Vec<crate::vault::VolunteerEntry>,
    #[serde(default)]
    pub publications: Vec<crate::vault::PublicationEntry>,
    #[serde(default)]
    pub languages: Vec<crate::vault::LanguageEntry>,
    pub compact: bool,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct VerifiedCoverLetter {
    pub basics: crate::vault::Basics,
    pub company: String,
    pub role: String,
    pub date: String,
    pub greeting: String,
    pub paragraphs: Vec<GroundedText>,
    pub signoff: String,
}

impl VerifiedCoverLetter {
    pub fn to_markdown(&self) -> String {
        let mut out = String::new();
        out.push_str(&format!("**Re: {} at {}**\n\n", self.role, self.company));
        out.push_str(&self.greeting);
        out.push_str("\n\n");
        for p in &self.paragraphs {
            out.push_str(&p.text);
            out.push_str("\n\n");
        }
        out.push_str(&self.signoff);
        out.push('\n');
        out
    }
}
