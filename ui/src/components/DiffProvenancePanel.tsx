import { useState } from "react";
import type { BulletDiff, VerificationReport } from "../api/types";

interface DiffProvenancePanelProps {
  report: VerificationReport | null;
  sourceTexts: Record<string, string>;
  hasPdfs: boolean;
  onManualOverrideExport: () => void;
  exportingOverride: boolean;
}

export function DiffProvenancePanel({
  report,
  sourceTexts,
  hasPdfs,
  onManualOverrideExport,
  exportingOverride,
}: DiffProvenancePanelProps) {
  const [selectedDiff, setSelectedDiff] = useState<BulletDiff | null>(null);
  const [overrideChecked, setOverrideChecked] = useState(false);

  if (!report) {
    return (
      <div className="panel muted">
        Run Auto Generate or Guided Q&amp;A to inspect word-level diffs, source provenance IDs, and verification alerts.
      </div>
    );
  }

  const activeDiff = selectedDiff ?? report.bullet_diffs[0] ?? null;

  return (
    <div style={{ display: "flex", flexDirection: "column", gap: 12 }}>
      <div className="panel" style={{ display: "flex", justifyContent: "space-between", alignItems: "center", gap: 8 }}>
        <div style={{ display: "flex", alignItems: "center", gap: 8 }}>
          <span className={`badge ${report.passed ? "badge-green" : "badge-red"}`}>
            {report.passed ? "VERIFIED PASS" : `BLOCKED (${report.error_count} ERRORS)`}
          </span>
          {report.warning_count > 0 && (
            <span className="badge badge-amber">{report.warning_count} WARNINGS</span>
          )}
          {report.repair_attempted && (
            <span className="badge">Auto-Repair Attempted</span>
          )}
        </div>
        {report.routed_missing_skills.length > 0 && (
          <span className="mono muted" style={{ fontSize: 11.5 }}>
            Stripped unverified skills -&gt; Missing: {report.routed_missing_skills.join(", ")}
          </span>
        )}
      </div>

      {report.violations.length > 0 && (
        <div style={{ display: "flex", flexDirection: "column", gap: 6 }}>
          {report.violations.map((v, idx) => (
            <div key={idx} className={v.severity === "Error" ? "alert-red" : "alert-amber"}>
              <div style={{ display: "flex", justifyContent: "space-between", marginBottom: 2 }}>
                <span className="mono" style={{ fontWeight: 600 }}>
                  [{v.layer}] {v.location}
                </span>
                <span className={`badge ${v.severity === "Error" ? "badge-red" : "badge-amber"}`}>
                  {v.severity}
                </span>
              </div>
              <div>{v.message}</div>
            </div>
          ))}
        </div>
      )}

      {!report.passed && !hasPdfs && (
        <div className="panel" style={{ borderColor: "var(--red)", display: "flex", justifyContent: "space-between", alignItems: "center", gap: 10 }}>
          <label className="check-row">
            <input
              type="checkbox"
              checked={overrideChecked}
              onChange={(e) => setOverrideChecked(e.target.checked)}
            />
            <span>I reviewed the unresolved verification flags above and explicitly override export.</span>
          </label>
          <button
            className="btn btn-danger btn-sm"
            disabled={!overrideChecked || exportingOverride}
            onClick={onManualOverrideExport}
          >
            {exportingOverride ? "Exporting..." : "Override & Render PDFs"}
          </button>
        </div>
      )}

      <div className="panel" style={{ display: "flex", flexDirection: "column", gap: 8 }}>
        <div className="label">
          Bullet Diffs &amp; Rewrite Ratios (click a row to inspect cited source provenance)
        </div>
        {report.bullet_diffs.length === 0 && (
          <div className="muted">No tailored bullet diffs recorded.</div>
        )}
        {report.bullet_diffs.map((diff, idx) => {
          const isSelected = activeDiff?.location === diff.location && activeDiff?.tailored_text === diff.tailored_text;
          const pct = Math.round(diff.rewrite_ratio * 100);
          return (
            <div
              key={`${diff.location}-${idx}`}
              onClick={() => setSelectedDiff(diff)}
              style={{
                border: `1px solid ${isSelected ? "var(--accent)" : "var(--border)"}`,
                background: isSelected ? "var(--accent-subtle)" : "var(--input-bg)",
                borderRadius: 3,
                padding: "8px 10px",
                cursor: "pointer",
                display: "flex",
                flexDirection: "column",
                gap: 4,
              }}
            >
              <div style={{ display: "flex", justifyContent: "space-between", alignItems: "center", gap: 8 }}>
                <span className="mono" style={{ fontSize: 11.5, fontWeight: 600 }}>
                  {diff.location}
                </span>
                <div style={{ display: "flex", gap: 6, alignItems: "center" }}>
                  <span className="mono badge">{diff.source_ids.join(", ")}</span>
                  <span className={`badge ${diff.rewrite_warning ? "badge-amber" : "badge-green"}`}>
                    Drift {pct}%
                  </span>
                </div>
              </div>
              <div style={{ fontSize: 12.5, lineHeight: 1.5 }}>
                {diff.segments.map((seg, si) => {
                  if (seg.kind === "Equal") return <span key={si}>{seg.text} </span>;
                  if (seg.kind === "Removed")
                    return (
                      <span key={si} className="diff-removed">
                        {seg.text}{" "}
                      </span>
                    );
                  return (
                    <span key={si} className="diff-added">
                      {seg.text}{" "}
                    </span>
                  );
                })}
              </div>
            </div>
          );
        })}
      </div>

      {activeDiff && (
        <div className="panel" style={{ display: "flex", flexDirection: "column", gap: 8 }}>
          <div className="label">
            Provenance Inspector — {activeDiff.location}
          </div>
          {activeDiff.source_ids.map((id) => (
            <div
              key={id}
              style={{
                border: "1px solid var(--border)",
                background: "var(--input-bg)",
                borderRadius: 3,
                padding: "7px 9px",
              }}
            >
              <div className="mono" style={{ fontSize: 11.5, fontWeight: 600, color: "var(--accent)", marginBottom: 3 }}>
                source_id: {id}
              </div>
              <div style={{ fontSize: 12.5, whiteSpace: "pre-wrap" }}>
                {sourceTexts[id] ?? "(Source text unavailable in current snapshot)"}
              </div>
            </div>
          ))}
        </div>
      )}
    </div>
  );
}
