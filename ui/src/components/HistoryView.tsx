import { useCallback, useEffect, useMemo, useRef, useState } from "react";
import {
  base64ToPdfBlobUrl,
  copyToClipboard,
  deleteApplication,
  formatAppError,
  getApplicationDetail,
  openFileInSystem,
  openFolder,
  searchApplications,
  updateApplicationNotes,
  updateApplicationStatus,
} from "../api/tauri";
import type {
  ApplicationDetail,
  ApplicationRecord,
  ApplicationSort,
  ApplicationStatus,
  BulletDiff,
} from "../api/types";
import { MatchScorePanel } from "./MatchScorePanel";

type InspectorTab = "resume" | "cover" | "jd" | "diff_notes";

interface HistoryViewProps {
  searchInputRef: React.RefObject<HTMLInputElement>;
  onReopenInWorkspace: (seed: {
    company: string;
    role: string;
    jobUrl: string;
    jdText: string;
  }) => void;
  onStatus: (busy: boolean, text: string) => void;
}

const ALL_STATUSES: ApplicationStatus[] = [
  "Draft",
  "Applied",
  "Interviewing",
  "Offer",
  "Rejected",
  "Archived",
];

function statusBadgeClass(status: ApplicationStatus): string {
  switch (status) {
    case "Offer":
    case "Interviewing":
      return "badge badge-green";
    case "Applied":
      return "badge";
    case "Rejected":
      return "badge badge-red";
    case "Archived":
    case "Draft":
    default:
      return "badge";
  }
}

export function HistoryView({
  searchInputRef,
  onReopenInWorkspace,
  onStatus,
}: HistoryViewProps) {
  const [query, setQuery] = useState("");
  const [statusFilter, setStatusFilter] = useState<string>("");
  const [modeFilter, setModeFilter] = useState<string>("");
  const [sortOrder, setSortOrder] = useState<ApplicationSort>("newest");

  const [items, setItems] = useState<ApplicationRecord[]>([]);
  const [selectedId, setSelectedId] = useState<string | null>(null);
  const [detail, setDetail] = useState<ApplicationDetail | null>(null);
  const [activeTab, setActiveTab] = useState<InspectorTab>("resume");
  const [showCoverPdf, setShowCoverPdf] = useState(false);

  const [selectedDiff, setSelectedDiff] = useState<BulletDiff | null>(null);
  const [notesDraft, setNotesDraft] = useState("");
  const [notesSavedLabel, setNotesSavedLabel] = useState<string | null>(null);

  const [confirmDeleteOpen, setConfirmDeleteOpen] = useState(false);
  const [deleteFilesToo, setDeleteFilesToo] = useState(false);
  const [errorMsg, setErrorMsg] = useState<string | null>(null);

  const notesTimerRef = useRef<number | null>(null);

  const refreshList = useCallback(async () => {
    try {
      const rows = await searchApplications({
        query: query.trim() || null,
        status: (statusFilter || null) as ApplicationStatus | null,
        mode: modeFilter || null,
        sort: sortOrder,
      });
      setItems(rows);
      if (rows.length > 0 && (!selectedId || !rows.some((r) => r.id === selectedId))) {
        setSelectedId(rows[0].id);
      } else if (rows.length === 0) {
        setSelectedId(null);
        setDetail(null);
      }
    } catch (e) {
      setErrorMsg(formatAppError(e));
    }
  }, [query, statusFilter, modeFilter, sortOrder, selectedId]);

  useEffect(() => {
    refreshList();
  }, [refreshList]);

  useEffect(() => {
    if (!selectedId) {
      setDetail(null);
      return;
    }
    let active = true;
    (async () => {
      try {
        const d = await getApplicationDetail(selectedId);
        if (!active) return;
        setDetail(d);
        setNotesDraft(d.record.interview_notes ?? "");
        setNotesSavedLabel(null);
        setSelectedDiff(d.bullet_diffs[0] ?? null);
        setConfirmDeleteOpen(false);
      } catch (e) {
        if (active) setErrorMsg(formatAppError(e));
      }
    })();
    return () => {
      active = false;
    };
  }, [selectedId]);

  // Blob URLs with deterministic revokeObjectURL cleanup
  const resumePdfUrl = useMemo(() => {
    if (!detail?.resume_pdf_base64) return null;
    return base64ToPdfBlobUrl(detail.resume_pdf_base64);
  }, [detail?.resume_pdf_base64]);

  const coverPdfUrl = useMemo(() => {
    if (!detail?.cover_letter_pdf_base64) return null;
    return base64ToPdfBlobUrl(detail.cover_letter_pdf_base64);
  }, [detail?.cover_letter_pdf_base64]);

  useEffect(() => {
    return () => {
      if (resumePdfUrl) URL.revokeObjectURL(resumePdfUrl);
    };
  }, [resumePdfUrl]);

  useEffect(() => {
    return () => {
      if (coverPdfUrl) URL.revokeObjectURL(coverPdfUrl);
    };
  }, [coverPdfUrl]);

  const handleStatusChange = async (nextStatus: ApplicationStatus) => {
    if (!detail) return;
    try {
      await updateApplicationStatus(detail.record.id, nextStatus);
      setDetail({ ...detail, record: { ...detail.record, status: nextStatus } });
      await refreshList();
      onStatus(false, `Updated status -> ${nextStatus}`);
    } catch (e) {
      setErrorMsg(formatAppError(e));
    }
  };

  const handleNotesChange = (nextNotes: string) => {
    setNotesDraft(nextNotes);
    setNotesSavedLabel("Saving...");
    if (notesTimerRef.current !== null) {
      window.clearTimeout(notesTimerRef.current);
    }
    const targetId = detail?.record.id;
    if (!targetId) return;
    notesTimerRef.current = window.setTimeout(async () => {
      try {
        await updateApplicationNotes(targetId, nextNotes);
        setNotesSavedLabel("Saved");
      } catch (e) {
        setErrorMsg(formatAppError(e));
        setNotesSavedLabel("Error");
      }
    }, 550);
  };

  useEffect(() => {
    return () => {
      if (notesTimerRef.current !== null) {
        window.clearTimeout(notesTimerRef.current);
      }
    };
  }, []);

  const handleConfirmDelete = async () => {
    if (!detail) return;
    try {
      await deleteApplication(detail.record.id, deleteFilesToo);
      setConfirmDeleteOpen(false);
      setDeleteFilesToo(false);
      setSelectedId(null);
      await refreshList();
      onStatus(false, "Application deleted");
    } catch (e) {
      setErrorMsg(formatAppError(e));
    }
  };

  const copyCover = async () => {
    const text = detail?.record.cover_letter_md ?? "";
    if (!text) return;
    try {
      await navigator.clipboard.writeText(text);
    } catch {
      await copyToClipboard(text);
    }
    onStatus(false, "Cover letter copied");
  };

  return (
    <div className="split-workbench">
      {/* Left Pane: Searchable Application List */}
      <div className="pane-left" style={{ gap: 8 }}>
        <div style={{ display: "flex", justifyContent: "space-between", alignItems: "center" }}>
          <span className="label">Applications</span>
          <span className="badge">{items.length} total</span>
        </div>

        <input
          ref={searchInputRef}
          type="text"
          value={query}
          onChange={(e) => setQuery(e.target.value)}
          placeholder="Search company, role, JD, or notes (Ctrl+F)..."
        />

        <div style={{ display: "grid", gridTemplateColumns: "1fr 1fr 1fr", gap: 6 }}>
          <select value={statusFilter} onChange={(e) => setStatusFilter(e.target.value)}>
            <option value="">All Statuses</option>
            {ALL_STATUSES.map((s) => (
              <option key={s} value={s}>
                {s}
              </option>
            ))}
          </select>
          <select value={modeFilter} onChange={(e) => setModeFilter(e.target.value)}>
            <option value="">All Modes</option>
            <option value="A">Auto (A)</option>
            <option value="B">Q&amp;A (B)</option>
            <option value="C">Review (C)</option>
          </select>
          <select
            value={sortOrder}
            onChange={(e) => setSortOrder(e.target.value as ApplicationSort)}
          >
            <option value="newest">Newest</option>
            <option value="highest_score">Highest Score</option>
            <option value="company_az">Company A-Z</option>
          </select>
        </div>

        {errorMsg && <div className="alert-red mono">{errorMsg}</div>}

        <div style={{ display: "flex", flexDirection: "column", gap: 4, overflowY: "auto", flex: 1 }}>
          {items.length === 0 ? (
            <div className="panel muted" style={{ fontSize: 12 }}>
              No matching applications found.
            </div>
          ) : (
            items.map((app) => {
              const score = (app.after_score ?? app.before_score)?.total ?? null;
              const isSelected = app.id === selectedId;
              const dateLabel = app.created_at.slice(0, 10);
              return (
                <button
                  key={app.id}
                  type="button"
                  onClick={() => setSelectedId(app.id)}
                  style={{
                    textAlign: "left",
                    padding: "8px 10px",
                    borderRadius: 3,
                    border: `1px solid ${isSelected ? "var(--accent)" : "var(--border)"}`,
                    background: isSelected ? "var(--accent-subtle)" : "var(--input-bg)",
                    color: "var(--text)",
                    cursor: "pointer",
                    display: "flex",
                    flexDirection: "column",
                    gap: 4,
                  }}
                >
                  <div style={{ display: "flex", justifyContent: "space-between", alignItems: "center", gap: 6 }}>
                    <strong style={{ fontSize: 12.5, overflow: "hidden", textOverflow: "ellipsis", whiteSpace: "nowrap" }}>
                      {app.company}
                    </strong>
                    {score !== null && (
                      <span className={`badge ${score >= 75 ? "badge-green" : score >= 55 ? "badge-amber" : "badge-red"}`}>
                        {score}/100
                      </span>
                    )}
                  </div>
                  <div className="muted" style={{ fontSize: 12, overflow: "hidden", textOverflow: "ellipsis", whiteSpace: "nowrap" }}>
                    {app.role}
                  </div>
                  <div style={{ display: "flex", justifyContent: "space-between", alignItems: "center", gap: 6 }}>
                    <div style={{ display: "flex", gap: 4, alignItems: "center" }}>
                      <span className={statusBadgeClass(app.status)}>{app.status}</span>
                      <span className="mono badge">{app.mode}</span>
                    </div>
                    <span className="mono muted" style={{ fontSize: 11 }}>
                      {dateLabel}
                    </span>
                  </div>
                </button>
              );
            })
          )}
        </div>
      </div>

      {/* Right Pane: 4-Tab Interview Prep Inspector */}
      <div className="pane-right">
        {!detail ? (
          <div className="pane-content">
            <div className="panel muted">Select an application from History to inspect its artifacts and interview notes.</div>
          </div>
        ) : (
          <>
            <div
              style={{
                padding: "10px 14px",
                background: "var(--surface)",
                borderBottom: "1px solid var(--border)",
                display: "flex",
                justifyContent: "space-between",
                alignItems: "center",
                gap: 10,
                flexWrap: "wrap",
              }}
            >
              <div>
                <div style={{ fontWeight: 600, fontSize: 14 }}>
                  {detail.record.company} — {detail.record.role}
                </div>
                <div className="mono muted" style={{ fontSize: 11 }}>
                  {detail.record.created_at.slice(0, 10)} · {detail.record.provider} / {detail.record.model_primary}
                </div>
              </div>

              <div style={{ display: "flex", gap: 6, alignItems: "center", flexWrap: "wrap" }}>
                <select
                  style={{ width: 130 }}
                  value={detail.record.status}
                  onChange={(e) => handleStatusChange(e.target.value as ApplicationStatus)}
                >
                  {ALL_STATUSES.map((s) => (
                    <option key={s} value={s}>
                      {s}
                    </option>
                  ))}
                </select>
                <button
                  type="button"
                  className="btn btn-sm"
                  onClick={() =>
                    onReopenInWorkspace({
                      company: detail.record.company,
                      role: detail.record.role,
                      jobUrl: detail.record.job_url ?? "",
                      jdText: detail.record.jd_text,
                    })
                  }
                >
                  Re-open in Workspace
                </button>
                {detail.record.folder_path && (
                  <button
                    type="button"
                    className="btn btn-sm"
                    onClick={() => openFolder(detail.record.folder_path!)}
                  >
                    Open Folder
                  </button>
                )}
                <button
                  type="button"
                  className="btn btn-danger btn-sm"
                  onClick={() => setConfirmDeleteOpen((v) => !v)}
                >
                  Delete
                </button>
              </div>
            </div>

            {confirmDeleteOpen && (
              <div
                className="alert-red"
                style={{
                  margin: "8px 14px 0",
                  display: "flex",
                  justifyContent: "space-between",
                  alignItems: "center",
                  gap: 10,
                  flexWrap: "wrap",
                }}
              >
                <label className="check-row">
                  <input
                    type="checkbox"
                    checked={deleteFilesToo}
                    onChange={(e) => setDeleteFilesToo(e.target.checked)}
                  />
                  <span>Also delete artifact folder from disk</span>
                </label>
                <div style={{ display: "flex", gap: 6 }}>
                  <button type="button" className="btn btn-sm" onClick={() => setConfirmDeleteOpen(false)}>
                    Cancel
                  </button>
                  <button type="button" className="btn btn-danger btn-sm" onClick={handleConfirmDelete}>
                    Confirm Delete
                  </button>
                </div>
              </div>
            )}

            <div className="tab-strip">
              <button
                type="button"
                className={`tab-btn ${activeTab === "resume" ? "active" : ""}`}
                onClick={() => setActiveTab("resume")}
              >
                1. Submitted Resume
              </button>
              <button
                type="button"
                className={`tab-btn ${activeTab === "cover" ? "active" : ""}`}
                onClick={() => setActiveTab("cover")}
              >
                2. Cover Letter
              </button>
              <button
                type="button"
                className={`tab-btn ${activeTab === "jd" ? "active" : ""}`}
                onClick={() => setActiveTab("jd")}
              >
                3. Original JD &amp; Match Score
              </button>
              <button
                type="button"
                className={`tab-btn ${activeTab === "diff_notes" ? "active" : ""}`}
                onClick={() => setActiveTab("diff_notes")}
              >
                4. Diff, Provenance &amp; Notes
              </button>
            </div>

            <div className="pane-content">
              {activeTab === "resume" && (
                <div style={{ display: "flex", flexDirection: "column", gap: 8, height: "100%" }}>
                  <div className="panel" style={{ display: "flex", justifyContent: "space-between", alignItems: "center" }}>
                    <div style={{ display: "flex", gap: 8, alignItems: "center" }}>
                      <span className="label">Submitted Resume PDF</span>
                      {detail.resume_page_count !== null && (
                        <span className={`badge ${detail.resume_page_count > 1 ? "badge-amber" : "badge-green"}`}>
                          {detail.resume_page_count} Page{detail.resume_page_count === 1 ? "" : "s"}
                        </span>
                      )}
                    </div>
                    {detail.resume_pdf_path && (
                      <button
                        type="button"
                        className="btn btn-sm"
                        onClick={() => openFileInSystem(detail.resume_pdf_path!)}
                      >
                        Open in External PDF Viewer
                      </button>
                    )}
                  </div>
                  {resumePdfUrl ? (
                    <iframe title="Submitted Resume PDF" className="pdf-frame" src={resumePdfUrl} />
                  ) : (
                    <div className="panel muted">No resume PDF recorded for this run (e.g. Mode C Review-only run).</div>
                  )}
                </div>
              )}

              {activeTab === "cover" && (
                <div style={{ display: "flex", flexDirection: "column", gap: 10, height: "100%" }}>
                  <div className="panel" style={{ display: "flex", justifyContent: "space-between", alignItems: "center" }}>
                    <div style={{ display: "flex", gap: 6 }}>
                      <button
                        type="button"
                        className={`btn btn-sm ${!showCoverPdf ? "btn-primary" : ""}`}
                        onClick={() => setShowCoverPdf(false)}
                      >
                        Plain Text
                      </button>
                      <button
                        type="button"
                        className={`btn btn-sm ${showCoverPdf ? "btn-primary" : ""}`}
                        disabled={!coverPdfUrl}
                        onClick={() => setShowCoverPdf(true)}
                      >
                        PDF Preview
                      </button>
                    </div>
                    <button
                      type="button"
                      className="btn btn-sm"
                      disabled={!detail.record.cover_letter_md}
                      onClick={copyCover}
                    >
                      Copy to Clipboard
                    </button>
                  </div>
                  {!showCoverPdf ? (
                    <div className="panel" style={{ whiteSpace: "pre-wrap", fontSize: 13 }}>
                      {detail.record.cover_letter_md || "No cover letter recorded for this run."}
                    </div>
                  ) : (
                    coverPdfUrl && (
                      <iframe title="Submitted Cover Letter PDF" className="pdf-frame" src={coverPdfUrl} />
                    )
                  )}
                </div>
              )}

              {activeTab === "jd" && (
                <div style={{ display: "flex", flexDirection: "column", gap: 12 }}>
                  <div className="panel" style={{ display: "flex", flexDirection: "column", gap: 6 }}>
                    <div style={{ display: "flex", justifyContent: "space-between", alignItems: "center" }}>
                      <span className="label">Preserved Job Description</span>
                      {detail.record.job_url && (
                        <a
                          href={detail.record.job_url}
                          target="_blank"
                          rel="noreferrer"
                          className="mono"
                          style={{ color: "var(--accent)", fontSize: 11.5 }}
                        >
                          {detail.record.job_url}
                        </a>
                      )}
                    </div>
                    <div style={{ whiteSpace: "pre-wrap", fontSize: 12.5, maxHeight: 260, overflowY: "auto" }}>
                      {detail.record.jd_text || "(No job description text recorded)"}
                    </div>
                  </div>

                  <MatchScorePanel
                    beforeScore={detail.record.before_score}
                    afterScore={detail.record.after_score}
                    reviewResult={detail.review}
                    onLaunchQaFromReview={() =>
                      onReopenInWorkspace({
                        company: detail.record.company,
                        role: detail.record.role,
                        jobUrl: detail.record.job_url ?? "",
                        jdText: detail.record.jd_text,
                      })
                    }
                  />
                </div>
              )}

              {activeTab === "diff_notes" && (
                <div style={{ display: "flex", flexDirection: "column", gap: 12 }}>
                  {/* Editable Interview Notes */}
                  <div className="panel" style={{ display: "flex", flexDirection: "column", gap: 6 }}>
                    <div style={{ display: "flex", justifyContent: "space-between", alignItems: "center" }}>
                      <span className="label">Interview Notes (Autosaved)</span>
                      {notesSavedLabel && (
                        <span className="mono muted" style={{ fontSize: 11 }}>
                          {notesSavedLabel}
                        </span>
                      )}
                    </div>
                    <textarea
                      rows={5}
                      value={notesDraft}
                      onChange={(e) => handleNotesChange(e.target.value)}
                      placeholder="Recruiter contacts, interview dates, technical questions asked, follow-up talking points..."
                    />
                  </div>

                  {/* Mode B Q&A Transcript */}
                  {detail.qa_sessions.length > 0 && (
                    <div className="panel" style={{ display: "flex", flexDirection: "column", gap: 8 }}>
                      <div className="label">Mode B Q&amp;A Talking Points ({detail.qa_sessions.length})</div>
                      {detail.qa_sessions.map((qa) => (
                        <div
                          key={qa.id}
                          style={{
                            border: "1px solid var(--border)",
                            borderRadius: 3,
                            padding: "7px 9px",
                            background: "var(--input-bg)",
                          }}
                        >
                          <div style={{ display: "flex", gap: 6, marginBottom: 4 }}>
                            <span className="mono badge">{qa.question_id}</span>
                            <span className="badge badge-amber">{qa.classification}</span>
                            {qa.saved_ref_id && (
                              <span className="mono badge badge-green">Saved: {qa.saved_ref_id}</span>
                            )}
                          </div>
                          <div style={{ fontWeight: 500, fontSize: 12.5 }}>{qa.question_text}</div>
                          <div className="muted" style={{ fontSize: 12, marginTop: 3 }}>
                            {qa.skipped ? "(Skipped)" : qa.answer_text || "(No answer)"}
                          </div>
                        </div>
                      ))}
                    </div>
                  )}

                  {/* Clickable Bullet Diffs + Provenance Inspector */}
                  <div className="panel" style={{ display: "flex", flexDirection: "column", gap: 8 }}>
                    <div className="label">Tailored Bullet Provenance (click to inspect source text)</div>
                    {detail.bullet_diffs.length === 0 ? (
                      <div className="muted">No bullet diffs recorded for this application.</div>
                    ) : (
                      detail.bullet_diffs.map((diff, idx) => {
                        const isSel =
                          selectedDiff?.location === diff.location &&
                          selectedDiff?.tailored_text === diff.tailored_text;
                        return (
                          <div
                            key={`${diff.location}-${idx}`}
                            onClick={() => setSelectedDiff(diff)}
                            style={{
                              border: `1px solid ${isSel ? "var(--accent)" : "var(--border)"}`,
                              background: isSel ? "var(--accent-subtle)" : "var(--input-bg)",
                              borderRadius: 3,
                              padding: "7px 9px",
                              cursor: "pointer",
                            }}
                          >
                            <div style={{ display: "flex", justifyContent: "space-between", marginBottom: 4 }}>
                              <span className="mono" style={{ fontSize: 11.5, fontWeight: 600 }}>
                                {diff.location}
                              </span>
                              <span className="mono badge">{diff.source_ids.join(", ")}</span>
                            </div>
                            <div style={{ fontSize: 12.5 }}>
                              {diff.segments.map((seg, si) =>
                                seg.kind === "Equal" ? (
                                  <span key={si}>{seg.text} </span>
                                ) : seg.kind === "Removed" ? (
                                  <span key={si} className="diff-removed">
                                    {seg.text}{" "}
                                  </span>
                                ) : (
                                  <span key={si} className="diff-added">
                                    {seg.text}{" "}
                                  </span>
                                ),
                              )}
                            </div>
                          </div>
                        );
                      })
                    )}
                  </div>

                  {selectedDiff && (
                    <div className="panel" style={{ display: "flex", flexDirection: "column", gap: 6 }}>
                      <div className="label">Vault Source Text — {selectedDiff.location}</div>
                      {selectedDiff.source_ids.map((id) => (
                        <div
                          key={id}
                          style={{
                            border: "1px solid var(--border)",
                            padding: "6px 8px",
                            borderRadius: 3,
                            background: "var(--input-bg)",
                          }}
                        >
                          <div className="mono" style={{ fontSize: 11, color: "var(--accent)" }}>
                            source_id: {id}
                          </div>
                          <div style={{ fontSize: 12.5 }}>
                            {detail.source_texts[id] ?? "(Source text unavailable)"}
                          </div>
                        </div>
                      ))}
                    </div>
                  )}
                </div>
              )}
            </div>
          </>
        )}
      </div>
    </div>
  );
}
