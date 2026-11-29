use serde::{Deserialize, Deserializer, Serialize};

use crate::llm::tolerant::{
    FlexibleBullet, deserialize_lenient_string, deserialize_null_default, deserialize_opt_string,
    deserialize_string_or_vec,
};

/// A piece of generated text paired with mandatory source provenance IDs.
/// Accepts either `{ "text": "...", "source_ids": [...] }` or a plain string (with empty `source_ids`,
/// caught by Layer 2 Source Provenance / Layer 5 Auto-Repair rather than crashing JSON parsing).
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct GroundedText {
    pub text: String,
    #[serde(default)]
    pub source_ids: Vec<String>,
}

impl<'de> Deserialize<'de> for GroundedText {
    fn deserialize<D>(deserializer: D) -> Result<Self, D::Error>
    where
        D: Deserializer<'de>,
    {
        #[derive(Deserialize)]
        struct Obj {
            #[serde(
                default,
                alias = "content",
                alias = "summary",
                alias = "paragraph",
                deserialize_with = "deserialize_lenient_string"
            )]
            text: String,
            #[serde(default, deserialize_with = "deserialize_string_or_vec")]
            source_ids: Vec<String>,
        }

        #[derive(Deserialize)]
        #[serde(untagged)]
        enum Helper {
            Plain(String),
            Obj(Obj),
        }

        match Helper::deserialize(deserializer)? {
            Helper::Plain(s) => Ok(Self {
                text: s.trim().to_string(),
                source_ids: Vec::new(),
            }),
            Helper::Obj(o) => Ok(Self {
                text: o.text,
                source_ids: o.source_ids,
            }),
        }
    }
}

/// Tailored bullet emitted by LLM.
/// Accepts plain string OR `{ "text"|"bullet"|"content"|"description": "...", "source_ids", "primary_source_id" }`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct DraftBullet {
    pub text: String,
    #[serde(default)]
    pub source_ids: Vec<String>,
    #[serde(default)]
    pub primary_source_id: Option<String>,
}

impl<'de> Deserialize<'de> for DraftBullet {
    fn deserialize<D>(deserializer: D) -> Result<Self, D::Error>
    where
        D: Deserializer<'de>,
    {
        let fb = FlexibleBullet::deserialize(deserializer)?;
        let meta = fb.into_text_and_meta();
        Ok(Self {
            text: meta.text,
            source_ids: meta.source_ids,
            primary_source_id: meta.primary_source_id,
        })
    }
}

/// Experience selection emitted by LLM. Authoritative employer/title/dates come ONLY from Vault.
/// Optional override fields exist solely to detect and reject LLM entity tampering in Layer 1.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct DraftExperienceSelection {
    #[serde(default, alias = "id", deserialize_with = "deserialize_lenient_string")]
    pub exp_id: String,
    #[serde(default, deserialize_with = "deserialize_opt_string")]
    pub company_override: Option<String>,
    #[serde(default, deserialize_with = "deserialize_opt_string")]
    pub title_override: Option<String>,
    #[serde(default, deserialize_with = "deserialize_opt_string")]
    pub start_date_override: Option<String>,
    #[serde(default, deserialize_with = "deserialize_opt_string")]
    pub end_date_override: Option<String>,
    #[serde(default, deserialize_with = "deserialize_null_default")]
    pub bullets: Vec<DraftBullet>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct DraftProjectSelection {
    #[serde(default, alias = "id", deserialize_with = "deserialize_lenient_string")]
    pub proj_id: String,
    #[serde(default, deserialize_with = "deserialize_opt_string")]
    pub name_override: Option<String>,
    #[serde(default, alias = "tech_stack", deserialize_with = "deserialize_string_or_vec")]
    pub technologies: Vec<String>,
    #[serde(default, deserialize_with = "deserialize_null_default")]
    pub bullets: Vec<DraftBullet>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct DraftEducationRef {
    #[serde(default, alias = "id", deserialize_with = "deserialize_lenient_string")]
    pub edu_id: String,
    #[serde(default, deserialize_with = "deserialize_opt_string")]
    pub institution_override: Option<String>,
    #[serde(default, deserialize_with = "deserialize_opt_string")]
    pub degree_override: Option<String>,
    #[serde(default, deserialize_with = "deserialize_opt_string")]
    pub end_date_override: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct DraftCertRef {
    #[serde(default, alias = "id", deserialize_with = "deserialize_lenient_string")]
    pub cert_id: String,
    #[serde(default, deserialize_with = "deserialize_opt_string")]
    pub name_override: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct DraftSkillItem {
    pub name: String,
    #[serde(default)]
    pub source_ids: Vec<String>,
}

impl<'de> Deserialize<'de> for DraftSkillItem {
    fn deserialize<D>(deserializer: D) -> Result<Self, D::Error>
    where
        D: Deserializer<'de>,
    {
        #[derive(Deserialize)]
        struct Obj {
            #[serde(default, alias = "skill", alias = "text", deserialize_with = "deserialize_lenient_string")]
            name: String,
            #[serde(default, deserialize_with = "deserialize_string_or_vec")]
            source_ids: Vec<String>,
        }
        #[derive(Deserialize)]
        #[serde(untagged)]
        enum Helper {
            Plain(String),
            Obj(Obj),
        }
        match Helper::deserialize(deserializer)? {
            Helper::Plain(s) => Ok(Self {
                name: s.trim().to_string(),
                source_ids: Vec::new(),
            }),
            Helper::Obj(o) => Ok(Self {
                name: o.name,
                source_ids: o.source_ids,
            }),
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct DraftSkillCategory {
    #[serde(default, alias = "name", alias = "group", deserialize_with = "deserialize_lenient_string")]
    pub category: String,
    #[serde(default, alias = "skills", deserialize_with = "deserialize_null_default")]
    pub items: Vec<DraftSkillItem>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct TailoredResumeDraft {
    #[serde(default, deserialize_with = "deserialize_opt_string")]
    pub headline: Option<String>,
    #[serde(default)]
    pub summary: Option<GroundedText>,
    #[serde(default, deserialize_with = "deserialize_null_default")]
    pub experience: Vec<DraftExperienceSelection>,
    #[serde(default, deserialize_with = "deserialize_null_default")]
    pub projects: Vec<DraftProjectSelection>,
    #[serde(default, deserialize_with = "deserialize_null_default")]
    pub education: Vec<DraftEducationRef>,
    #[serde(default, deserialize_with = "deserialize_null_default")]
    pub certifications: Vec<DraftCertRef>,
    #[serde(default, deserialize_with = "deserialize_null_default")]
    pub skills: Vec<DraftSkillCategory>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct TailoredCoverLetterDraft {
    #[serde(default, deserialize_with = "deserialize_lenient_string")]
    pub greeting: String,
    #[serde(default, deserialize_with = "deserialize_null_default")]
    pub paragraphs: Vec<GroundedText>,
    #[serde(default, deserialize_with = "deserialize_lenient_string")]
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
