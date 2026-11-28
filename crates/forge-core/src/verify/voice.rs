use serde::{Deserialize, Serialize};

use crate::verify::{Severity, Violation, ViolationLayer};

/// Default AI/corporate cliché blocklist.
pub const DEFAULT_CLICHE_BLOCKLIST: &[&str] = &[
    "spearheaded",
    "synergized",
    "leveraged",
    "cutting-edge",
    "robust",
    "seamless",
    "holistic",
    "dynamic",
    "passionate about",
    "proven track record",
    "delve",
    "elevate",
    "game-changing",
    "fostered",
    "testament to",
    "in today's fast-paced",
    "thrilled to apply",
    "excited to apply",
];

pub const DEFAULT_REWRITE_RATIO_WARNING_THRESHOLD: f64 = 0.65;

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct VoiceConfig {
    pub blocklist: Vec<String>,
    pub max_cover_letter_paragraphs: usize,
    pub max_em_dashes_cover_letter: usize,
    pub rewrite_ratio_warning_threshold: f64,
}

impl Default for VoiceConfig {
    fn default() -> Self {
        Self {
            blocklist: DEFAULT_CLICHE_BLOCKLIST
                .iter()
                .map(|s| (*s).to_string())
                .collect(),
            max_cover_letter_paragraphs: 3,
            max_em_dashes_cover_letter: 2,
            rewrite_ratio_warning_threshold: DEFAULT_REWRITE_RATIO_WARNING_THRESHOLD,
        }
    }
}

/// Check text against the cliché blocklist, skipping any phrase that literally appears
/// in the author's own Master Resume or `user_bio.md` (allowlist exception).
pub fn lint_cliches(
    location: &str,
    text: &str,
    author_voice_corpus: &str,
    config: &VoiceConfig,
) -> Vec<Violation> {
    let lower_text = text.to_lowercase();
    let lower_author = author_voice_corpus.to_lowercase();
    let mut violations = Vec::new();

    for phrase in &config.blocklist {
        let p = phrase.trim().to_lowercase();
        if p.is_empty() {
            continue;
        }
        if contains_word_phrase(&lower_text, &p) && !contains_word_phrase(&lower_author, &p) {
            violations.push(Violation {
                layer: ViolationLayer::VoiceLinter,
                severity: Severity::Error,
                location: location.to_string(),
                message: format!(
                    "{location}: contains banned AI/corporate cliché '{phrase}' not present in author's Vault/Bio"
                ),
                offending_token: Some(phrase.clone()),
            });
        }
    }
    violations
}

/// Check cover-letter structural & tone constraints (<= 3 paragraphs, no generic openings, em-dash cap).
pub fn lint_cover_letter_voice(
    paragraphs: &[String],
    author_voice_corpus: &str,
    config: &VoiceConfig,
) -> Vec<Violation> {
    let mut violations = Vec::new();

    if paragraphs.len() > config.max_cover_letter_paragraphs {
        violations.push(Violation {
            layer: ViolationLayer::VoiceLinter,
            severity: Severity::Error,
            location: "cover_letter".into(),
            message: format!(
                "cover_letter: {} paragraphs exceeds maximum of {}",
                paragraphs.len(),
                config.max_cover_letter_paragraphs
            ),
            offending_token: None,
        });
    }

    let mut total_em_dashes = 0usize;
    for (idx, p) in paragraphs.iter().enumerate() {
        let loc = format!("cover_letter.paragraph[{idx}]");
        violations.extend(lint_cliches(&loc, p, author_voice_corpus, config));
        total_em_dashes += p.matches('—').count() + p.matches("--").count();

        if idx == 0 {
            let lower = p.trim().to_lowercase();
            for banned_open in [
                "i am writing to express my interest",
                "i am excited to apply",
                "i am thrilled to apply",
                "please accept this letter",
            ] {
                if lower.contains(banned_open) {
                    violations.push(Violation {
                        layer: ViolationLayer::VoiceLinter,
                        severity: Severity::Error,
                        location: loc.clone(),
                        message: format!(
                            "{loc}: uses generic cover letter opening '{banned_open}'"
                        ),
                        offending_token: Some(banned_open.to_string()),
                    });
                }
            }
        }
    }

    if total_em_dashes > config.max_em_dashes_cover_letter {
        violations.push(Violation {
            layer: ViolationLayer::VoiceLinter,
            severity: Severity::Warning,
            location: "cover_letter".into(),
            message: format!(
                "cover_letter: contains {total_em_dashes} em-dashes (recommended max {})",
                config.max_em_dashes_cover_letter
            ),
            offending_token: None,
        });
    }

    violations
}

/// Compute normalized word divergence ratio in `[0.0, 1.0]` between source bullet and tailored bullet.
/// `0.0` = identical words; `1.0` = completely different wording.
pub fn compute_rewrite_ratio(source_text: &str, tailored_text: &str) -> f64 {
    let src_words = tokenize_words(source_text);
    let dst_words = tokenize_words(tailored_text);
    if src_words.is_empty() && dst_words.is_empty() {
        return 0.0;
    }
    if src_words.is_empty() || dst_words.is_empty() {
        return 1.0;
    }
    let lcs = word_lcs_len(&src_words, &dst_words);
    let max_len = src_words.len().max(dst_words.len());
    1.0 - (lcs as f64 / max_len as f64)
}

fn tokenize_words(s: &str) -> Vec<String> {
    s.split_whitespace()
        .map(|w| {
            w.trim_matches(|c: char| !c.is_alphanumeric() && c != '%' && c != '$')
                .to_lowercase()
        })
        .filter(|w| !w.is_empty())
        .collect()
}

fn word_lcs_len(a: &[String], b: &[String]) -> usize {
    let mut dp = vec![vec![0usize; b.len() + 1]; a.len() + 1];
    for i in 1..=a.len() {
        for j in 1..=b.len() {
            dp[i][j] = if a[i - 1] == b[j - 1] {
                dp[i - 1][j - 1] + 1
            } else {
                dp[i - 1][j].max(dp[i][j - 1])
            };
        }
    }
    dp[a.len()][b.len()]
}

fn contains_word_phrase(haystack_lower: &str, phrase_lower: &str) -> bool {
    let mut start = 0;
    while let Some(pos) = haystack_lower[start..].find(phrase_lower) {
        let abs_start = start + pos;
        let abs_end = abs_start + phrase_lower.len();
        let left_ok = abs_start == 0
            || !haystack_lower[..abs_start]
                .chars()
                .next_back()
                .unwrap_or(' ')
                .is_alphanumeric();
        let right_ok = abs_end == haystack_lower.len()
            || !haystack_lower[abs_end..]
                .chars()
                .next()
                .unwrap_or(' ')
                .is_alphanumeric();
        if left_ok && right_ok {
            return true;
        }
        start = abs_start + phrase_lower.len();
    }
    false
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn cliche_flagged_unless_present_in_author_vault() {
        let cfg = VoiceConfig::default();
        let author = "Built a Rust service for log processing.";
        let bad = lint_cliches(
            "exp_01.bullet[0]",
            "Spearheaded a robust, cutting-edge Rust service.",
            author,
            &cfg,
        );
        assert_eq!(bad.len(), 3);

        let author_with_robust = "Built a robust Rust service for log processing.";
        let allowed = lint_cliches(
            "exp_01.bullet[0]",
            "Built a robust Rust service for log processing.",
            author_with_robust,
            &cfg,
        );
        assert!(allowed.is_empty());
    }

    #[test]
    fn rewrite_ratio_detects_excessive_drift() {
        let src = "Built a Rust log ingestion daemon processing 45,000 events/sec with 38% lower memory.";
        let minor = "Built a Rust log ingestion service processing 45,000 events/sec with 38% lower memory.";
        let major = "Architected high-scale telemetry pipelines in systems infrastructure handling 45,000 events/sec and 38% memory savings.";

        assert!(compute_rewrite_ratio(src, minor) < 0.25);
        assert!(compute_rewrite_ratio(src, major) > 0.65);
    }
}
