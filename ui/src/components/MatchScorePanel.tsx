import type { MatchScore, ResumeReviewResult } from "../api/types";

interface MatchScorePanelProps {
  beforeScore: MatchScore | null;
  afterScore: MatchScore | null;
  reviewResult: ResumeReviewResult | null;
  onLaunchQaFromReview: (gapContext?: string) => void;
}

function ScoreBars({ label, score }: { label: string; score: MatchScore }) {
  const rows = [
    { name: "Hard Skills", value: score.hard_skills, max: 40 },
    { name: "Experience Relevance", value: score.experience_relevance, max: 30 },
    { name: "Impact & Specificity", value: score.impact_specificity, max: 15 },
    { name: "Preferred & Domain", value: score.preferred_domain, max: 15 },
  ];

  const badgeClass =
    score.total >= 75 ? "badge badge-green" : score.total >= 55 ? "badge badge-amber" : "badge badge-red";

  return (
    <div className="panel" style={{ display: "flex", flexDirection: "column", gap: 8 }}>
      <div style={{ display: "flex", justifyContent: "space-between", alignItems: "center" }}>
        <span className="label">{label}</span>
        <span className={badgeClass}>{score.total} / 100</span>
      </div>
      <div style={{ display: "flex", flexDirection: "column", gap: 6 }}>
        {rows.map((r) => {
          const pct = Math.min(100, Math.round((r.value / r.max) * 100));
          return (
            <div key={r.name} style={{ display: "flex", flexDirection: "column", gap: 2 }}>
              <div style={{ display: "flex", justifyContent: "space-between", fontSize: 11.5 }}>
                <span>{r.name}</span>
                <span className="mono muted">
                  {r.value}/{r.max}
                </span>
              </div>
              <div
                style={{
                  height: 5,
                  background: "var(--surface-2)",
                  border: "1px solid var(--border)",
                  borderRadius: 2,
                  overflow: "hidden",
                }}
              >
                <div
                  style={{
                    width: `${pct}%`,
                    height: "100%",
                    background: "var(--accent)",
                  }}
                />
              </div>
            </div>
          );
        })}
      </div>
      {score.verdict && (
        <div style={{ fontSize: 12, color: "var(--text-muted)", borderTop: "1px solid var(--border)", paddingTop: 6 }}>
          {score.verdict}
        </div>
      )}
    </div>
  );
}

export function MatchScorePanel({
  beforeScore,
  afterScore,
  reviewResult,
  onLaunchQaFromReview,
}: MatchScorePanelProps) {
  const activeScore = afterScore ?? beforeScore ?? reviewResult?.match_score ?? null;

  if (!activeScore && !reviewResult) {
    return (
      <div className="panel muted">
        Run Auto Generate, Guided Q&amp;A, or Review &amp; Score to view deterministic Match Score breakdown and gap audit.
      </div>
    );
  }

  const delta = beforeScore && afterScore ? afterScore.total - beforeScore.total : null;

  return (
    <div style={{ display: "flex", flexDirection: "column", gap: 12 }}>
      {delta !== null && (
        <div className="panel" style={{ display: "flex", justifyContent: "space-between", alignItems: "center" }}>
          <span style={{ fontSize: 12, fontWeight: 500 }}>Match Score Delta (Before -&gt; After Tailoring)</span>
          <span className={`badge ${delta >= 0 ? "badge-green" : "badge-red"}`}>
            {beforeScore!.total} -&gt; {afterScore!.total} ({delta >= 0 ? `+${delta}` : delta})
          </span>
        </div>
      )}

      {(beforeScore || afterScore) && (
        <div style={{ display: "grid", gridTemplateColumns: beforeScore && afterScore ? "1fr 1fr" : "1fr", gap: 10 }}>
          {beforeScore && <ScoreBars label="Before Tailoring" score={beforeScore} />}
          {afterScore && <ScoreBars label="After Tailoring" score={afterScore} />}
        </div>
      )}

      {!beforeScore && !afterScore && reviewResult?.match_score && (
        <ScoreBars label="JD Match Score" score={reviewResult.match_score} />
      )}

      {activeScore && (
        <div className="panel" style={{ display: "grid", gridTemplateColumns: "1fr 1fr 1fr", gap: 10 }}>
          <div>
            <div className="label" style={{ marginBottom: 6 }}>
              Matched ({activeScore.matched_requirements.length})
            </div>
            <div style={{ display: "flex", flexWrap: "wrap", gap: 4 }}>
              {activeScore.matched_requirements.map((item) => (
                <span key={item} className="badge badge-green">
                  {item}
                </span>
              ))}
              {activeScore.matched_requirements.length === 0 && <span className="muted">None</span>}
            </div>
          </div>

          <div>
            <div className="label" style={{ marginBottom: 6 }}>
              Partial ({activeScore.partial_matches.length})
            </div>
            <div style={{ display: "flex", flexWrap: "wrap", gap: 4 }}>
              {activeScore.partial_matches.map((item) => (
                <span key={item} className="badge badge-amber">
                  {item}
                </span>
              ))}
              {activeScore.partial_matches.length === 0 && <span className="muted">None</span>}
            </div>
          </div>

          <div>
            <div className="label" style={{ marginBottom: 6 }}>
              Missing ({activeScore.missing_requirements.length})
            </div>
            <div style={{ display: "flex", flexWrap: "wrap", gap: 4 }}>
              {activeScore.missing_requirements.map((item) => (
                <span key={item} className="badge badge-red">
                  {item}
                </span>
              ))}
              {activeScore.missing_requirements.length === 0 && <span className="muted">None</span>}
            </div>
          </div>
        </div>
      )}

      {reviewResult && (
        <>
          <div className="panel">
            <div style={{ display: "flex", justifyContent: "space-between", alignItems: "center", marginBottom: 6 }}>
              <span className="label">Strength Audit</span>
              <button className="btn btn-primary btn-sm" onClick={() => onLaunchQaFromReview()}>
                Launch Mode B Q&amp;A to Fill Gaps
              </button>
            </div>
            <div style={{ fontSize: 12.5 }}>{reviewResult.strength_summary}</div>
          </div>

          {reviewResult.top_5_fixes.length > 0 && (
            <div className="panel" style={{ display: "flex", flexDirection: "column", gap: 8 }}>
              <div className="label">Top Actionable Fixes</div>
              {reviewResult.top_5_fixes.map((fix, idx) => (
                <div
                  key={idx}
                  style={{
                    borderTop: idx > 0 ? "1px solid var(--border)" : "none",
                    paddingTop: idx > 0 ? 8 : 0,
                    display: "flex",
                    justifyContent: "space-between",
                    alignItems: "flex-start",
                    gap: 10,
                  }}
                >
                  <div>
                    <div style={{ fontWeight: 600, fontSize: 12.5 }}>
                      {idx + 1}. {fix.title}
                    </div>
                    <div className="muted" style={{ fontSize: 12 }}>
                      {fix.rationale}
                    </div>
                    <div className="mono" style={{ fontSize: 11.5, marginTop: 2 }}>
                      Gap Q: {fix.gap_question}
                    </div>
                  </div>
                  <button
                    className="btn btn-sm"
                    onClick={() => onLaunchQaFromReview(fix.gap_question)}
                  >
                    Ask via Q&amp;A
                  </button>
                </div>
              ))}
            </div>
          )}

          {reviewResult.bullet_diagnostics.length > 0 && (
            <div className="panel" style={{ display: "flex", flexDirection: "column", gap: 10 }}>
              <div className="label">Bullet-by-Bullet Diagnostics</div>
              {reviewResult.bullet_diagnostics.map((diag, idx) => (
                <div
                  key={`${diag.bullet_id}-${idx}`}
                  style={{
                    borderTop: idx > 0 ? "1px solid var(--border)" : "none",
                    paddingTop: idx > 0 ? 8 : 0,
                    display: "flex",
                    flexDirection: "column",
                    gap: 4,
                  }}
                >
                  <div style={{ display: "flex", justifyContent: "space-between", gap: 8 }}>
                    <span className="badge">{diag.bullet_id}</span>
                    <span className="badge badge-amber">{diag.issue}</span>
                  </div>
                  <div className="muted" style={{ fontSize: 12 }}>
                    Original: {diag.original_text}
                  </div>
                  {diag.rewrite_options.map((opt, oi) => (
                    <div key={oi} className="mono" style={{ fontSize: 11.5, paddingLeft: 8, borderLeft: "2px solid var(--accent)" }}>
                      Option {oi + 1}: {opt}
                    </div>
                  ))}
                </div>
              ))}
            </div>
          )}
        </>
      )}
    </div>
  );
}
