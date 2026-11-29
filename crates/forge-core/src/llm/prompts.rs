use crate::vault::GroundingContext;
use crate::verify::VerificationReport;

pub const SYSTEM_STYLE_RULES: &str = r#"You are a precise technical resume & cover letter editor. Follow ALL rules strictly:
1. ZERO HALLUCINATION:
   - Never invent employers, job titles, employment dates, schools, degrees, or certifications. Return ONLY immutable IDs (`exp_01`, `proj_01`, `edu_01`, `cert_01`).
   - Every tailored bullet, summary, skill item, and cover-letter paragraph MUST cite non-empty `source_ids` from the provided Vault/Bio/Refs/Q&A.
   - Every number, percentage, currency value, multiplier, count, or year MUST appear verbatim in its cited `source_ids`. Never invent or extrapolate metrics.
   - Every skill listed MUST explicitly exist in the provided Vault, Bio, selected Reference Docs, or Q&A answers. Put missing JD skills in `missing_requirements`—never in Skills.
2. AUTHOR VOICE & MINIMAL-EDIT BIAS:
   - Prefer selecting and lightly adjusting the author's exact existing bullets rather than rewriting from scratch.
   - Match the direct, plain-spoken technical tone of `user_bio.md` Writing Style Samples.
   - Use concrete technical nouns and simple active verbs (built, automated, configured, reduced, patched, migrated).
   - BANNED CLICHÉS (unless literally in author's Vault/Bio): spearheaded, synergized, leveraged, cutting-edge, robust, seamless, holistic, dynamic, passionate about, proven track record, delve, elevate, game-changing, fostered, testament to, in today's fast-paced.
   - Cover letters MUST be at most 3 crisp paragraphs, direct and specific—no generic openings ("I am thrilled to apply...") and avoid excessive em-dashes."#;

pub fn build_context_prompt(ctx: &GroundingContext) -> String {
    let mut out = String::new();
    out.push_str("=== MASTER RESUME (YAML) ===\n");
    if let Ok(yaml) = ctx.master_resume.to_yaml_string() {
        out.push_str(&yaml);
    }
    if !ctx.user_bio.raw_markdown.trim().is_empty() {
        out.push_str("\n=== USER BIO & WRITING STYLE SAMPLES ===\n");
        out.push_str(&ctx.user_bio.raw_markdown);
    }
    if !ctx.reference_docs.is_empty() {
        out.push_str("\n=== SELECTED REFERENCE DOCS ===\n");
        for doc in &ctx.reference_docs {
            out.push_str(&format!("[{}] {}:\n{}\n\n", doc.id, doc.title, doc.content));
        }
    }
    if !ctx.qa_answers.is_empty() {
        out.push_str("\n=== VERIFIED Q&A ANSWERS ===\n");
        for qa in &ctx.qa_answers {
            if !qa.answer.trim().is_empty() {
                out.push_str(&format!("[{}] Q: {}\nA: {}\n\n", qa.id, qa.question, qa.answer));
            }
        }
    }
    out
}

pub fn build_auto_generate_prompt(
    ctx: &GroundingContext,
    company: &str,
    role: &str,
    jd_text: &str,
) -> String {
    format!(
        "{}\n\n=== TARGET ROLE ===\nCompany: {}\nRole: {}\nJob Description:\n{}\n\n\
        === 1-PAGE RESUME BUDGET & FORMATTING RULES ===\n\
        - Strict 1 US Letter page budget: NEVER dump 10+ bullets into one role.\n\
        - For a single primary role, select at most 5-7 highest-impact bullets aligned to the JD; for multiple roles/projects, budget proportionally (3-5 bullets on primary role, 2-3 on secondary roles/projects, ~10-12 total bullets max).\n\
        - Keep `summary` to 2-3 concise lines.\n\
        - Write plain literal UTF-8 strings (`$200k+`, `C#`, `100%`, `N10-009`) — NEVER escape `$`, `#`, `%` with backslashes like `\\$`.\n\n\
        Return a single JSON object with keys:\n\
        - `before_score`: {{ hard_skills (0-40), experience_relevance (0-30), impact_specificity (0-15), preferred_domain (0-15), total, matched_requirements, partial_matches, missing_requirements, verdict }}\n\
        - `after_score`: same structure reflecting the tailored resume\n\
        - `resume`: {{ headline, summary: {{text, source_ids}}, experience: [{{exp_id, bullets: [{{text, source_ids, primary_source_id}}]}}], projects: [{{proj_id, technologies, bullets}}], education: [{{edu_id}}], certifications: [{{cert_id}}], skills: [{{category, items: [{{name, source_ids}}]}}] }}\n\
        - `cover_letter`: {{ greeting, paragraphs: [{{text, source_ids}}], signoff }}",
        build_context_prompt(ctx),
        company,
        role,
        jd_text
    )
}

pub fn build_qa_gap_analysis_prompt(
    ctx: &GroundingContext,
    company: &str,
    role: &str,
    jd_text: &str,
) -> String {
    format!(
        "{}\n\n=== TARGET ROLE ===\nCompany: {}\nRole: {}\nJob Description:\n{}\n\n\
        Perform Pass 1 Gap Analysis using strict FACT / ESTIMATE / UNKNOWN classification (never guess).\n\
        Return JSON with:\n\
        - `before_score`: MatchScore object\n\
        - `questions`: 3 to 6 concrete, non-fluffy questions targeting unrecorded metrics, scale, or adjacent tools:\n\
          [{{ id: \"qa_01\", question: \"...\", classification: \"UNKNOWN\" | \"ESTIMATE\" | \"FACT\", target_gap: \"...\" }}]",
        build_context_prompt(ctx),
        company,
        role,
        jd_text
    )
}

pub fn build_review_prompt(
    ctx: &GroundingContext,
    company: Option<&str>,
    role: Option<&str>,
    jd_text: Option<&str>,
) -> String {
    let target = match jd_text {
        Some(jd) if !jd.trim().is_empty() => format!(
            "=== TARGET JD ({} - {}) ===\n{}",
            company.unwrap_or("Target Company"),
            role.unwrap_or("Target Role"),
            jd
        ),
        _ => "=== STANDALONE REVIEW (No JD provided; perform general clarity, specificity, and ATS audit) ===".to_string(),
    };
    format!(
        "{}\n\n{}\n\nReturn JSON with:\n\
        - `match_score`: MatchScore object (or null if standalone)\n\
        - `strength_summary`: concise 2-3 sentence assessment\n\
        - `bullet_diagnostics`: [{{ bullet_id, original_text, issue, rewrite_options: [\"... [ADD REAL METRIC: ...]\"] }}]\n\
        - `missing_requirements`: [\"...\"]\n\
        - `top_5_fixes`: [{{ title, rationale, gap_question }}]",
        build_context_prompt(ctx),
        target
    )
}

pub fn build_repair_prompt(
    original_json: &str,
    report: &VerificationReport,
) -> String {
    let issues = report
        .error_messages()
        .into_iter()
        .enumerate()
        .map(|(i, m)| format!("{}. {}", i + 1, m))
        .collect::<Vec<_>>()
        .join("\n");

    format!(
        "Your previous JSON output failed deterministic verification:\n{}\n\n\
        Previous JSON:\n{}\n\n\
        Fix ONLY the listed violations while preserving valid structure, strict `source_ids`, exact verified metrics, and author voice. Return ONLY the corrected JSON.",
        issues, original_json
    )
}
