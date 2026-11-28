use std::collections::HashMap;

use crate::verify::{Severity, Violation, ViolationLayer};

/// Layer 2: Verify every claim/bullet/skill has non-empty `source_ids` that all exist
/// in the authoritative `source_map`.
pub fn check_source_provenance(
    location: &str,
    source_ids: &[String],
    source_map: &HashMap<String, String>,
) -> Vec<Violation> {
    let mut violations = Vec::new();
    if source_ids.is_empty() {
        violations.push(Violation {
            layer: ViolationLayer::SourceProvenance,
            severity: Severity::Error,
            location: location.to_string(),
            message: format!("{location}: missing mandatory source_ids provenance"),
            offending_token: None,
        });
        return violations;
    }

    for id in source_ids {
        let trimmed = id.trim();
        if trimmed.is_empty() || !source_map.contains_key(trimmed) {
            violations.push(Violation {
                layer: ViolationLayer::SourceProvenance,
                severity: Severity::Error,
                location: location.to_string(),
                message: format!(
                    "{location}: unknown or unverified source_id '{id}' not present in Vault/Bio/Selected Refs/Q&A"
                ),
                offending_token: Some(id.clone()),
            });
        }
    }
    violations
}
