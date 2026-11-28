use std::collections::HashMap;
use std::sync::OnceLock;

use regex::Regex;

use crate::verify::{Severity, Violation, ViolationLayer};

fn metric_regex() -> &'static Regex {
    static RE: OnceLock<Regex> = OnceLock::new();
    RE.get_or_init(|| {
        // Matches currency ($1.2M, $50,000), percentages (38%, 99.9%), multipliers (3x, 10x),
        // numbers with optional units/suffixes (45,000, 150ms, 45k, 14), and years.
        Regex::new(
            r"(?i)(?:\$\d[\d,]*(?:\.\d+)?(?:\s*[kmbt])?|\b\d[\d,]*(?:\.\d+)?\s*%|\b\d+(?:\.\d+)?x\b|\b\d[\d,]*(?:\.\d+)?(?:\s*(?:ms|sec|secs|seconds|min|mins|minutes|hr|hrs|hours|days|weeks|months|years|yrs|gb|tb|mb|kb|k|m|b))?\+?)"
        )
        .expect("valid metric regex")
    })
}

/// Normalize a numeric/metric token for verbatim comparison against source text.
/// Strips thousands commas, collapses spaces before `%`/units, and lowercases suffixes.
pub fn normalize_metric_token(raw: &str) -> String {
    raw.trim()
        .replace(',', "")
        .split_whitespace()
        .collect::<Vec<_>>()
        .join("")
        .to_lowercase()
}

/// Extract normalized metric/numeric tokens from a piece of text.
pub fn extract_metrics(text: &str) -> Vec<String> {
    metric_regex()
        .find_iter(text)
        .map(|m| normalize_metric_token(m.as_str()))
        .filter(|tok| !tok.is_empty())
        .collect()
}

/// Layer 3: Verify every extracted metric/number/currency/date/multiplier in `generated_text`
/// appears in the normalized combined text of its cited `source_ids`.
pub fn check_metric_integrity(
    location: &str,
    generated_text: &str,
    source_ids: &[String],
    source_map: &HashMap<String, String>,
) -> Vec<Violation> {
    let extracted = extract_metrics(generated_text);
    if extracted.is_empty() {
        return Vec::new();
    }

    let mut combined_source = String::new();
    for id in source_ids {
        if let Some(src) = source_map.get(id.trim()) {
            combined_source.push(' ');
            combined_source.push_str(src);
        }
    }

    let normalized_source = normalize_corpus(&combined_source);
    let source_tokens: Vec<String> = extract_metrics(&combined_source);

    let mut violations = Vec::new();
    for tok in extracted {
        let found = source_tokens.iter().any(|s| s == &tok) || normalized_source.contains(&tok);
        if !found {
            violations.push(Violation {
                layer: ViolationLayer::MetricIntegrity,
                severity: Severity::Error,
                location: location.to_string(),
                message: format!(
                    "{location}: contains unverified number/metric '{tok}' not found in cited source_ids [{}]",
                    source_ids.join(", ")
                ),
                offending_token: Some(tok),
            });
        }
    }
    violations
}

fn normalize_corpus(text: &str) -> String {
    // Normalize commas in numbers like "45,000" -> "45000" and spaces before "%" ("40 %" -> "40%").
    let no_commas = text.replace(',', "").to_lowercase();
    let re_pct = Regex::new(r"(\d)\s+%").expect("valid pct regex");
    re_pct.replace_all(&no_commas, "$1%").to_string()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn normalizes_commas_and_rejects_invented_metrics() {
        let mut map = HashMap::new();
        map.insert(
            "exp_01_b1".into(),
            "Built a Rust daemon processing 45,000 events/sec with 38% lower memory.".into(),
        );

        let ok = check_metric_integrity(
            "exp_01.bullet[0]",
            "Built Rust daemon handling 45000 events/sec and 38% less RAM.",
            &["exp_01_b1".into()],
            &map,
        );
        assert!(ok.is_empty(), "expected valid metrics, got {ok:?}");

        let bad = check_metric_integrity(
            "exp_01.bullet[0]",
            "Built Rust daemon handling 45000 events/sec with 99.9% uptime and 3x throughput.",
            &["exp_01_b1".into()],
            &map,
        );
        assert_eq!(bad.len(), 2);
        assert!(bad.iter().any(|v| v.offending_token.as_deref() == Some("99.9%")));
        assert!(bad.iter().any(|v| v.offending_token.as_deref() == Some("3x")));
    }
}
