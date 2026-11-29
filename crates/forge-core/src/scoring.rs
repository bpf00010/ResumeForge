use serde::{Deserialize, Serialize};

use crate::error::{ForgeError, Result};
use crate::llm::tolerant::{
    deserialize_flexible_u8, deserialize_lenient_string, deserialize_string_or_vec,
};

/// Maximum points per rubric dimension.
pub const MAX_HARD_SKILLS: u8 = 40;
pub const MAX_EXPERIENCE_RELEVANCE: u8 = 30;
pub const MAX_IMPACT_SPECIFICITY: u8 = 15;
pub const MAX_PREFERRED_DOMAIN: u8 = 15;

/// Deterministic 0-100 Match Score rubric enforced in Rust.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct MatchScore {
    /// Explicit coverage of required technical stack, tools, and certifications (0-40).
    #[serde(deserialize_with = "deserialize_flexible_u8")]
    pub hard_skills: u8,
    /// Alignment of roles, projects, and responsibilities with JD duties (0-30).
    #[serde(deserialize_with = "deserialize_flexible_u8")]
    pub experience_relevance: u8,
    /// Verified metrics, scope, and concrete technical outcomes (0-15).
    #[serde(deserialize_with = "deserialize_flexible_u8")]
    pub impact_specificity: u8,
    /// Nice-to-have tools, environment fit, and terminology overlap (0-15).
    #[serde(deserialize_with = "deserialize_flexible_u8")]
    pub preferred_domain: u8,
    /// Enforced sum: `hard_skills + experience_relevance + impact_specificity + preferred_domain`.
    #[serde(default, deserialize_with = "deserialize_flexible_u8")]
    pub total: u8,
    #[serde(default, deserialize_with = "deserialize_string_or_vec")]
    pub matched_requirements: Vec<String>,
    #[serde(default, deserialize_with = "deserialize_string_or_vec")]
    pub partial_matches: Vec<String>,
    #[serde(default, deserialize_with = "deserialize_string_or_vec")]
    pub missing_requirements: Vec<String>,
    #[serde(default, deserialize_with = "deserialize_lenient_string")]
    pub verdict: String,
}

impl MatchScore {
    /// Construct a validated `MatchScore`, computing `total` deterministically from components.
    pub fn new(
        hard_skills: u8,
        experience_relevance: u8,
        impact_specificity: u8,
        preferred_domain: u8,
        matched_requirements: Vec<String>,
        partial_matches: Vec<String>,
        missing_requirements: Vec<String>,
        verdict: impl Into<String>,
    ) -> Result<Self> {
        let total = hard_skills
            .saturating_add(experience_relevance)
            .saturating_add(impact_specificity)
            .saturating_add(preferred_domain);
        let score = Self {
            hard_skills,
            experience_relevance,
            impact_specificity,
            preferred_domain,
            total,
            matched_requirements,
            partial_matches,
            missing_requirements,
            verdict: verdict.into(),
        };
        score.validate()?;
        Ok(score)
    }

    /// Recompute `total` from components after deserializing untrusted LLM output, then validate bounds.
    pub fn normalize_and_validate(mut self) -> Result<Self> {
        self.hard_skills = self.hard_skills.min(MAX_HARD_SKILLS);
        self.experience_relevance = self.experience_relevance.min(MAX_EXPERIENCE_RELEVANCE);
        self.impact_specificity = self.impact_specificity.min(MAX_IMPACT_SPECIFICITY);
        self.preferred_domain = self.preferred_domain.min(MAX_PREFERRED_DOMAIN);
        self.total = self.computed_total();
        self.validate()?;
        Ok(self)
    }

    /// Exact sum of the 4 rubric components.
    pub fn computed_total(&self) -> u8 {
        self.hard_skills + self.experience_relevance + self.impact_specificity + self.preferred_domain
    }

    /// Enforce rubric bounds and exact sum invariant.
    pub fn validate(&self) -> Result<()> {
        if self.hard_skills > MAX_HARD_SKILLS {
            return Err(ForgeError::Validation(format!(
                "hard_skills {} exceeds max {}",
                self.hard_skills, MAX_HARD_SKILLS
            )));
        }
        if self.experience_relevance > MAX_EXPERIENCE_RELEVANCE {
            return Err(ForgeError::Validation(format!(
                "experience_relevance {} exceeds max {}",
                self.experience_relevance, MAX_EXPERIENCE_RELEVANCE
            )));
        }
        if self.impact_specificity > MAX_IMPACT_SPECIFICITY {
            return Err(ForgeError::Validation(format!(
                "impact_specificity {} exceeds max {}",
                self.impact_specificity, MAX_IMPACT_SPECIFICITY
            )));
        }
        if self.preferred_domain > MAX_PREFERRED_DOMAIN {
            return Err(ForgeError::Validation(format!(
                "preferred_domain {} exceeds max {}",
                self.preferred_domain, MAX_PREFERRED_DOMAIN
            )));
        }
        let expected = self.computed_total();
        if self.total != expected {
            return Err(ForgeError::Validation(format!(
                "MatchScore invariant violated: total {} != component sum {}",
                self.total, expected
            )));
        }
        Ok(())
    }
}

/// Deterministic keyword-coverage helper for baseline scoring and tests.
pub fn compute_keyword_coverage(jd_keywords: &[String], candidate_corpus: &str) -> (Vec<String>, Vec<String>, u8) {
    let lower = candidate_corpus.to_lowercase();
    let mut matched = Vec::new();
    let mut missing = Vec::new();

    for kw in jd_keywords {
        let needle = kw.trim();
        if needle.is_empty() {
            continue;
        }
        if contains_token(&lower, &needle.to_lowercase()) {
            matched.push(needle.to_string());
        } else {
            missing.push(needle.to_string());
        }
    }

    let total_reqs = matched.len() + missing.len();
    let hard_skills = if total_reqs == 0 {
        MAX_HARD_SKILLS
    } else {
        ((matched.len() as f64 / total_reqs as f64) * MAX_HARD_SKILLS as f64).round() as u8
    };

    (matched, missing, hard_skills.min(MAX_HARD_SKILLS))
}

fn contains_token(haystack_lower: &str, needle_lower: &str) -> bool {
    if needle_lower.len() <= 2 || !needle_lower.chars().all(|c| c.is_alphanumeric()) {
        return haystack_lower.contains(needle_lower);
    }
    haystack_lower
        .split(|c: char| !c.is_alphanumeric() && c != '+' && c != '#' && c != '.')
        .any(|tok| tok == needle_lower)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn match_score_enforces_exact_sum_and_bounds() {
        let ok = MatchScore::new(
            32,
            24,
            12,
            10,
            vec!["Rust".into(), "SQLite".into()],
            vec!["Tauri".into()],
            vec!["Kubernetes".into()],
            "Strong systems fit.",
        )
        .unwrap();
        assert_eq!(ok.total, 78);
        assert!(ok.validate().is_ok());

        let mut tampered = ok.clone();
        tampered.total = 99;
        assert!(tampered.validate().is_err());

        let mut overflow = ok.clone();
        overflow.hard_skills = 41;
        overflow.total = 41 + 24 + 12 + 10;
        assert!(overflow.validate().is_err());
    }

    #[test]
    fn normalize_and_validate_fixes_mismatched_llm_total_and_caps_bounds() {
        let raw = MatchScore {
            hard_skills: 45,
            experience_relevance: 25,
            impact_specificity: 10,
            preferred_domain: 10,
            total: 12,
            matched_requirements: vec!["Rust".into()],
            partial_matches: vec![],
            missing_requirements: vec![],
            verdict: "Good fit.".into(),
        };
        let normalized = raw.normalize_and_validate().unwrap();
        assert_eq!(normalized.hard_skills, 40);
        assert_eq!(normalized.total, 85);
    }
}
