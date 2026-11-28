pub mod diff;
pub mod entity_lock;
pub mod metrics;
pub mod provenance;
pub mod skills;
pub mod voice;

use std::collections::HashSet;

use serde::{Deserialize, Serialize};

use crate::vault::GroundingContext;
use crate::verify::diff::{BulletDiff, word_diff};
use crate::verify::entity_lock::{
    TailoredCoverLetterDraft, TailoredResumeDraft, VerifiedBullet, VerifiedCoverLetter,
    VerifiedExperience, VerifiedProject, VerifiedResume, VerifiedSkillCategory,
};
use crate::verify::metrics::check_metric_integrity;
use crate::verify::provenance::check_source_provenance;
use crate::verify::skills::{SkillAllowlist, filter_and_check_skills};
use crate::verify::voice::{VoiceConfig, compute_rewrite_ratio, lint_cliches, lint_cover_letter_voice};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum ViolationLayer {
    EntityLock,
    SourceProvenance,
    MetricIntegrity,
    SkillAllowlist,
    VoiceLinter,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum Severity {
    Error,
    Warning,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Violation {
    pub layer: ViolationLayer,
    pub severity: Severity,
    pub location: String,
    pub message: String,
    pub offending_token: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct VerificationReport {
    pub passed: bool,
    pub error_count: usize,
    pub warning_count: usize,
    pub violations: Vec<Violation>,
    pub routed_missing_skills: Vec<String>,
    pub bullet_diffs: Vec<BulletDiff>,
    pub repair_attempted: bool,
}

impl VerificationReport {
    pub fn error_messages(&self) -> Vec<String> {
        self.violations
            .iter()
            .filter(|v| v.severity == Severity::Error)
            .map(|v| v.message.clone())
            .collect()
    }
}

pub struct VerificationOutput {
    pub resume: VerifiedResume,
    pub cover_letter: VerifiedCoverLetter,
    pub report: VerificationReport,
}

/// Deterministic 5-layer verification + canonical entity assembly.
/// Never trusts LLM employer names, titles, dates, education, or certifications.
pub fn verify_and_assemble(
    ctx: &GroundingContext,
    resume_draft: &TailoredResumeDraft,
    cover_draft: &TailoredCoverLetterDraft,
    company: &str,
    role: &str,
    date: &str,
    voice_config: &VoiceConfig,
) -> VerificationOutput {
    let source_map = ctx.source_text_map();
    let author_voice = ctx.author_voice_corpus();
    let allowlist = SkillAllowlist::from_context(ctx);

    let mut violations: Vec<Violation> = Vec::new();
    let mut routed_missing_skills: Vec<String> = Vec::new();
    let mut bullet_diffs: Vec<BulletDiff> = Vec::new();

    // Summary verification
    let verified_summary = if let Some(summary) = &resume_draft.summary {
        let loc = "summary";
        violations.extend(check_source_provenance(loc, &summary.source_ids, &source_map));
        violations.extend(check_metric_integrity(
            loc,
            &summary.text,
            &summary.source_ids,
            &source_map,
        ));
        violations.extend(lint_cliches(loc, &summary.text, &author_voice, voice_config));
        Some(summary.clone())
    } else {
        None
    };

    // Layer 1 + 2 + 3 + 5 on Experience
    let mut verified_experience = Vec::new();
    for sel in &resume_draft.experience {
        let loc_base = format!("experience[{}]", sel.exp_id);
        let Some(master_exp) = ctx
            .master_resume
            .experience
            .iter()
            .find(|e| e.id == sel.exp_id)
        else {
            violations.push(Violation {
                layer: ViolationLayer::EntityLock,
                severity: Severity::Error,
                location: loc_base.clone(),
                message: format!("{loc_base}: unknown experience ID '{}' not in Master Resume", sel.exp_id),
                offending_token: Some(sel.exp_id.clone()),
            });
            continue;
        };

        // Detect any LLM tampering on immutable entity fields
        check_immutable_override(&loc_base, "company", sel.company_override.as_deref(), &master_exp.company, &mut violations);
        check_immutable_override(&loc_base, "title", sel.title_override.as_deref(), &master_exp.title, &mut violations);
        check_immutable_override(&loc_base, "start_date", sel.start_date_override.as_deref(), &master_exp.start_date, &mut violations);
        if let Some(end_ovr) = sel.end_date_override.as_deref() {
            let expected = master_exp.end_date.as_deref().unwrap_or("Present");
            if !eq_norm(end_ovr, expected) {
                violations.push(Violation {
                    layer: ViolationLayer::EntityLock,
                    severity: Severity::Error,
                    location: loc_base.clone(),
                    message: format!("{loc_base}: LLM altered immutable end_date '{end_ovr}' (canonical: '{expected}')"),
                    offending_token: Some(end_ovr.to_string()),
                });
            }
        }

        let mut verified_bullets = Vec::new();
        for (bi, b) in sel.bullets.iter().enumerate() {
            let b_loc = format!("{loc_base}.bullet[{bi}]");
            violations.extend(check_source_provenance(&b_loc, &b.source_ids, &source_map));
            violations.extend(check_metric_integrity(&b_loc, &b.text, &b.source_ids, &source_map));
            violations.extend(lint_cliches(&b_loc, &b.text, &author_voice, voice_config));

            let primary_id = b
                .primary_source_id
                .clone()
                .or_else(|| b.source_ids.first().cloned());
            if let Some(pid) = &primary_id
                && let Some(src_text) = source_map.get(pid)
            {
                let ratio = compute_rewrite_ratio(src_text, &b.text);
                let warn = ratio > voice_config.rewrite_ratio_warning_threshold;
                if warn {
                    violations.push(Violation {
                        layer: ViolationLayer::VoiceLinter,
                        severity: Severity::Warning,
                        location: b_loc.clone(),
                        message: format!(
                            "{b_loc}: rewrite ratio {:.0}% exceeds {:.0}% threshold vs source {pid}",
                            ratio * 100.0,
                            voice_config.rewrite_ratio_warning_threshold * 100.0
                        ),
                        offending_token: None,
                    });
                }
                bullet_diffs.push(BulletDiff {
                    location: b_loc,
                    primary_source_id: Some(pid.clone()),
                    source_ids: b.source_ids.clone(),
                    source_text: src_text.clone(),
                    tailored_text: b.text.clone(),
                    rewrite_ratio: ratio,
                    rewrite_warning: warn,
                    segments: word_diff(src_text, &b.text),
                });
            }

            verified_bullets.push(VerifiedBullet {
                text: b.text.clone(),
                source_ids: b.source_ids.clone(),
                primary_source_id: primary_id,
            });
        }

        verified_experience.push(VerifiedExperience {
            id: master_exp.id.clone(),
            company: master_exp.company.clone(),
            title: master_exp.title.clone(),
            location: master_exp.location.clone(),
            employment_type: master_exp.employment_type.clone(),
            start_date: master_exp.start_date.clone(),
            end_date: master_exp.end_date.clone(),
            is_current: master_exp.is_current,
            bullets: verified_bullets,
        });
    }

    // Layer 1 + 2 + 3 + 4 + 5 on Projects
    let mut verified_projects = Vec::new();
    for sel in &resume_draft.projects {
        let loc_base = format!("projects[{}]", sel.proj_id);
        let Some(master_proj) = ctx
            .master_resume
            .projects
            .iter()
            .find(|p| p.id == sel.proj_id)
        else {
            violations.push(Violation {
                layer: ViolationLayer::EntityLock,
                severity: Severity::Error,
                location: loc_base.clone(),
                message: format!("{loc_base}: unknown project ID '{}' not in Master Resume", sel.proj_id),
                offending_token: Some(sel.proj_id.clone()),
            });
            continue;
        };

        check_immutable_override(&loc_base, "name", sel.name_override.as_deref(), &master_proj.name, &mut violations);

        let (verified_tech, rejected_tech, tech_violations) =
            filter_and_check_skills(&format!("{loc_base}.technologies"), &sel.technologies, &allowlist);
        violations.extend(tech_violations);
        routed_missing_skills.extend(rejected_tech);

        let mut verified_bullets = Vec::new();
        for (bi, b) in sel.bullets.iter().enumerate() {
            let b_loc = format!("{loc_base}.bullet[{bi}]");
            violations.extend(check_source_provenance(&b_loc, &b.source_ids, &source_map));
            violations.extend(check_metric_integrity(&b_loc, &b.text, &b.source_ids, &source_map));
            violations.extend(lint_cliches(&b_loc, &b.text, &author_voice, voice_config));

            let primary_id = b
                .primary_source_id
                .clone()
                .or_else(|| b.source_ids.first().cloned());
            if let Some(pid) = &primary_id
                && let Some(src_text) = source_map.get(pid)
            {
                let ratio = compute_rewrite_ratio(src_text, &b.text);
                let warn = ratio > voice_config.rewrite_ratio_warning_threshold;
                if warn {
                    violations.push(Violation {
                        layer: ViolationLayer::VoiceLinter,
                        severity: Severity::Warning,
                        location: b_loc.clone(),
                        message: format!(
                            "{b_loc}: rewrite ratio {:.0}% exceeds {:.0}% threshold vs source {pid}",
                            ratio * 100.0,
                            voice_config.rewrite_ratio_warning_threshold * 100.0
                        ),
                        offending_token: None,
                    });
                }
                bullet_diffs.push(BulletDiff {
                    location: b_loc,
                    primary_source_id: Some(pid.clone()),
                    source_ids: b.source_ids.clone(),
                    source_text: src_text.clone(),
                    tailored_text: b.text.clone(),
                    rewrite_ratio: ratio,
                    rewrite_warning: warn,
                    segments: word_diff(src_text, &b.text),
                });
            }

            verified_bullets.push(VerifiedBullet {
                text: b.text.clone(),
                source_ids: b.source_ids.clone(),
                primary_source_id: primary_id,
            });
        }

        verified_projects.push(VerifiedProject {
            id: master_proj.id.clone(),
            name: master_proj.name.clone(),
            subtitle_or_role: master_proj.subtitle_or_role.clone(),
            url: master_proj.url.clone(),
            technologies: if verified_tech.is_empty() && sel.technologies.is_empty() {
                master_proj.technologies.clone()
            } else {
                verified_tech
            },
            start_date: master_proj.start_date.clone(),
            end_date: master_proj.end_date.clone(),
            bullets: verified_bullets,
        });
    }

    // Layer 1 on Education
    let mut verified_education = Vec::new();
    for edu_ref in &resume_draft.education {
        let loc = format!("education[{}]", edu_ref.edu_id);
        let Some(master_edu) = ctx
            .master_resume
            .education
            .iter()
            .find(|e| e.id == edu_ref.edu_id)
        else {
            violations.push(Violation {
                layer: ViolationLayer::EntityLock,
                severity: Severity::Error,
                location: loc.clone(),
                message: format!("{loc}: unknown education ID '{}' not in Master Resume", edu_ref.edu_id),
                offending_token: Some(edu_ref.edu_id.clone()),
            });
            continue;
        };
        check_immutable_override(&loc, "institution", edu_ref.institution_override.as_deref(), &master_edu.institution, &mut violations);
        check_immutable_override(&loc, "degree", edu_ref.degree_override.as_deref(), &master_edu.degree, &mut violations);
        if let Some(end_ovr) = edu_ref.end_date_override.as_deref()
            && let Some(canon_end) = master_edu.end_date.as_deref()
            && !eq_norm(end_ovr, canon_end)
        {
            violations.push(Violation {
                layer: ViolationLayer::EntityLock,
                severity: Severity::Error,
                location: loc,
                message: format!("education[{}]: LLM altered immutable end_date '{end_ovr}' (canonical: '{canon_end}')", edu_ref.edu_id),
                offending_token: Some(end_ovr.to_string()),
            });
        }
        verified_education.push(master_edu.clone());
    }

    // Layer 1 on Certifications
    let mut verified_certs = Vec::new();
    for cert_ref in &resume_draft.certifications {
        let loc = format!("certifications[{}]", cert_ref.cert_id);
        let Some(master_cert) = ctx
            .master_resume
            .certifications
            .iter()
            .find(|c| c.id == cert_ref.cert_id)
        else {
            violations.push(Violation {
                layer: ViolationLayer::EntityLock,
                severity: Severity::Error,
                location: loc.clone(),
                message: format!("{loc}: unknown certification ID '{}' not in Master Resume", cert_ref.cert_id),
                offending_token: Some(cert_ref.cert_id.clone()),
            });
            continue;
        };
        check_immutable_override(&loc, "name", cert_ref.name_override.as_deref(), &master_cert.name, &mut violations);
        verified_certs.push(master_cert.clone());
    }

    // Layer 2 + 4 on Skills
    let mut verified_skills = Vec::new();
    for cat in &resume_draft.skills {
        let loc = format!("skills[{}]", cat.category);
        let mut names = Vec::new();
        for item in &cat.items {
            violations.extend(check_source_provenance(&loc, &item.source_ids, &source_map));
            names.push(item.name.clone());
        }
        let (ok_skills, bad_skills, skill_violations) =
            filter_and_check_skills(&loc, &names, &allowlist);
        violations.extend(skill_violations);
        routed_missing_skills.extend(bad_skills);

        if !ok_skills.is_empty() {
            verified_skills.push(VerifiedSkillCategory {
                category: cat.category.clone(),
                items: ok_skills,
            });
        }
    }

    // Layer 2 + 3 + 5 on Cover Letter
    let mut cl_texts = Vec::new();
    for (idx, para) in cover_draft.paragraphs.iter().enumerate() {
        let loc = format!("cover_letter.paragraph[{idx}]");
        violations.extend(check_source_provenance(&loc, &para.source_ids, &source_map));
        violations.extend(check_metric_integrity(&loc, &para.text, &para.source_ids, &source_map));
        cl_texts.push(para.text.clone());
    }
    violations.extend(lint_cover_letter_voice(&cl_texts, &author_voice, voice_config));

    // Deduplicate routed missing skills
    let mut seen_missing = HashSet::new();
    routed_missing_skills.retain(|s| seen_missing.insert(s.to_lowercase()));

    let error_count = violations
        .iter()
        .filter(|v| v.severity == Severity::Error)
        .count();
    let warning_count = violations
        .iter()
        .filter(|v| v.severity == Severity::Warning)
        .count();

    let verified_resume = VerifiedResume {
        basics: ctx.master_resume.basics.clone(),
        headline: resume_draft
            .headline
            .clone()
            .or_else(|| ctx.master_resume.basics.headline.clone()),
        summary: verified_summary,
        experience: verified_experience,
        projects: verified_projects,
        education: verified_education,
        certifications: verified_certs,
        skills: verified_skills,
        awards: ctx.master_resume.awards.clone(),
        leadership_and_volunteer: ctx.master_resume.leadership_and_volunteer.clone(),
        publications: ctx.master_resume.publications.clone(),
        languages: ctx.master_resume.languages.clone(),
        compact: false,
    };

    let verified_cover_letter = VerifiedCoverLetter {
        basics: ctx.master_resume.basics.clone(),
        company: company.to_string(),
        role: role.to_string(),
        date: date.to_string(),
        greeting: cover_draft.greeting.clone(),
        paragraphs: cover_draft.paragraphs.clone(),
        signoff: cover_draft.signoff.clone(),
    };

    VerificationOutput {
        resume: verified_resume,
        cover_letter: verified_cover_letter,
        report: VerificationReport {
            passed: error_count == 0,
            error_count,
            warning_count,
            violations,
            routed_missing_skills,
            bullet_diffs,
            repair_attempted: false,
        },
    }
}

fn check_immutable_override(
    loc: &str,
    field: &str,
    provided: Option<&str>,
    canonical: &str,
    violations: &mut Vec<Violation>,
) {
    if let Some(val) = provided
        && !eq_norm(val, canonical)
    {
        violations.push(Violation {
            layer: ViolationLayer::EntityLock,
            severity: Severity::Error,
            location: loc.to_string(),
            message: format!(
                "{loc}: LLM attempted to alter immutable {field} '{val}' (canonical: '{canonical}')"
            ),
            offending_token: Some(val.to_string()),
        });
    }
}

fn eq_norm(a: &str, b: &str) -> bool {
    a.trim().eq_ignore_ascii_case(b.trim())
}
