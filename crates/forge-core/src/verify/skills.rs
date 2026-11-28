use std::collections::HashSet;

use crate::vault::GroundingContext;
use crate::verify::{Severity, Violation, ViolationLayer};

/// Build an allowlist of explicit skills/technologies plus full lowercase corpus for verification.
pub struct SkillAllowlist {
    explicit_lower: HashSet<String>,
    corpus_lower: String,
}

impl SkillAllowlist {
    pub fn from_context(ctx: &GroundingContext) -> Self {
        let mut explicit_lower = HashSet::new();
        for cat in &ctx.master_resume.skills {
            for item in &cat.items {
                let t = item.trim().to_lowercase();
                if !t.is_empty() {
                    explicit_lower.insert(t);
                }
            }
        }
        for proj in &ctx.master_resume.projects {
            for tech in &proj.technologies {
                let t = tech.trim().to_lowercase();
                if !t.is_empty() {
                    explicit_lower.insert(t);
                }
            }
        }
        let corpus_lower = ctx.combined_corpus().to_lowercase();
        Self {
            explicit_lower,
            corpus_lower,
        }
    }

    /// Returns true if `skill` case-insensitively matches an explicit skill or appears as a
    /// whole token/phrase inside the Vault, Bio, selected Reference Docs, or Q&A answers.
    pub fn is_verified(&self, skill: &str) -> bool {
        let needle = skill.trim().to_lowercase();
        if needle.is_empty() {
            return false;
        }
        if self.explicit_lower.contains(&needle) {
            return true;
        }
        contains_phrase(&self.corpus_lower, &needle)
    }
}

/// Layer 4 check for a list of skills, returning violations and verified/rejected partitions.
pub fn filter_and_check_skills(
    location: &str,
    skills: &[String],
    allowlist: &SkillAllowlist,
) -> (Vec<String>, Vec<String>, Vec<Violation>) {
    let mut verified = Vec::new();
    let mut rejected = Vec::new();
    let mut violations = Vec::new();

    for skill in skills {
        let trimmed = skill.trim();
        if trimmed.is_empty() {
            continue;
        }
        if allowlist.is_verified(trimmed) {
            verified.push(trimmed.to_string());
        } else {
            rejected.push(trimmed.to_string());
            violations.push(Violation {
                layer: ViolationLayer::SkillAllowlist,
                severity: Severity::Error,
                location: location.to_string(),
                message: format!(
                    "{location}: unverified skill '{trimmed}' not found in Vault, Bio, selected Refs, or Q&A; routed to missing_requirements"
                ),
                offending_token: Some(trimmed.to_string()),
            });
        }
    }

    (verified, rejected, violations)
}

fn contains_phrase(corpus_lower: &str, needle_lower: &str) -> bool {
    let mut start = 0;
    while let Some(pos) = corpus_lower[start..].find(needle_lower) {
        let abs_start = start + pos;
        let abs_end = abs_start + needle_lower.len();
        let left_ok = abs_start == 0
            || !is_ident_char(corpus_lower[..abs_start].chars().next_back().unwrap_or(' '));
        let right_ok = abs_end == corpus_lower.len()
            || !is_ident_char(corpus_lower[abs_end..].chars().next().unwrap_or(' '));
        if left_ok && right_ok {
            return true;
        }
        start = abs_start + needle_lower.len();
    }
    false
}

fn is_ident_char(c: char) -> bool {
    c.is_alphanumeric() || c == '_'
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::vault::{QaAnswerSource, UserBio, sample_master_resume};

    #[test]
    fn allows_vault_and_qa_skills_and_rejects_hallucinated_jd_keyword() {
        let ctx = GroundingContext {
            master_resume: sample_master_resume(),
            user_bio: UserBio::default(),
            reference_docs: vec![],
            qa_answers: vec![QaAnswerSource {
                id: "qa_01".into(),
                question: "Have you used Terraform?".into(),
                answer: "Managed AWS VPC modules with Terraform.".into(),
            }],
        };
        let allowlist = SkillAllowlist::from_context(&ctx);
        let (verified, rejected, violations) = filter_and_check_skills(
            "skills.Infra",
            &["Rust".into(), "terraform".into(), "Kubernetes".into()],
            &allowlist,
        );
        assert_eq!(verified, vec!["Rust", "terraform"]);
        assert_eq!(rejected, vec!["Kubernetes"]);
        assert_eq!(violations.len(), 1);
    }
}
