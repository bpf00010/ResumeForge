use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum DiffKind {
    Equal,
    Removed,
    Added,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct DiffSegment {
    pub kind: DiffKind,
    pub text: String,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct BulletDiff {
    pub location: String,
    pub primary_source_id: Option<String>,
    pub source_ids: Vec<String>,
    pub source_text: String,
    pub tailored_text: String,
    pub rewrite_ratio: f64,
    pub rewrite_warning: bool,
    pub segments: Vec<DiffSegment>,
}

/// Compute a word-level diff using LCS over whitespace-delimited words.
pub fn word_diff(source: &str, tailored: &str) -> Vec<DiffSegment> {
    let a: Vec<&str> = source.split_whitespace().collect();
    let b: Vec<&str> = tailored.split_whitespace().collect();

    let mut dp = vec![vec![0usize; b.len() + 1]; a.len() + 1];
    for i in (0..a.len()).rev() {
        for j in (0..b.len()).rev() {
            dp[i][j] = if a[i] == b[j] {
                dp[i + 1][j + 1] + 1
            } else {
                dp[i + 1][j].max(dp[i][j + 1])
            };
        }
    }

    let mut raw: Vec<DiffSegment> = Vec::new();
    let (mut i, mut j) = (0, 0);
    while i < a.len() && j < b.len() {
        if a[i] == b[j] {
            push_segment(&mut raw, DiffKind::Equal, a[i]);
            i += 1;
            j += 1;
        } else if dp[i + 1][j] >= dp[i][j + 1] {
            push_segment(&mut raw, DiffKind::Removed, a[i]);
            i += 1;
        } else {
            push_segment(&mut raw, DiffKind::Added, b[j]);
            j += 1;
        }
    }
    while i < a.len() {
        push_segment(&mut raw, DiffKind::Removed, a[i]);
        i += 1;
    }
    while j < b.len() {
        push_segment(&mut raw, DiffKind::Added, b[j]);
        j += 1;
    }
    raw
}

fn push_segment(out: &mut Vec<DiffSegment>, kind: DiffKind, word: &str) {
    if let Some(last) = out.last_mut()
        && last.kind == kind
    {
        last.text.push(' ');
        last.text.push_str(word);
        return;
    }
    out.push(DiffSegment {
        kind,
        text: word.to_string(),
    });
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn word_diff_highlights_minimal_edit() {
        let segs = word_diff(
            "Built a Rust log daemon processing 45,000 events/sec.",
            "Built a Rust telemetry daemon processing 45,000 events/sec.",
        );
        assert_eq!(
            segs,
            vec![
                DiffSegment {
                    kind: DiffKind::Equal,
                    text: "Built a Rust".into()
                },
                DiffSegment {
                    kind: DiffKind::Removed,
                    text: "log".into()
                },
                DiffSegment {
                    kind: DiffKind::Added,
                    text: "telemetry".into()
                },
                DiffSegment {
                    kind: DiffKind::Equal,
                    text: "daemon processing 45,000 events/sec.".into()
                },
            ]
        );
    }
}
