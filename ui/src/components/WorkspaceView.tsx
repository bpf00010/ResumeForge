import { useEffect, useMemo, useState } from "react";
import {
  base64ToPdfBlobUrl,
  copyToClipboard,
  formatAppError,
  openOutputFolder,
  providerListModels,
  workspaceExportPdfsOverride,
  workspaceRunAuto,
  workspaceRunQaPass1,
  workspaceRunQaPass2,
  workspaceRunReview,
} from "../api/tauri";
import type {
  AppSettings,
  DetectedProviderInfo,
  EnvironmentScanResult,
  ModelInfo,
  ProviderId,
  QaGapAnalysisResult,
  QaUserAnswer,
  ReferenceDoc,
  ResumeReviewResult,
  WorkspaceRunResult,
} from "../api/types";
import { DiffProvenancePanel } from "./DiffProvenancePanel";
import { MatchScorePanel } from "./MatchScorePanel";
import { ModelCombobox } from "./ModelCombobox";
import { OnboardingBar } from "./OnboardingBar";

type ModeKind = "auto" | "qa" | "review";
type RightTab = "preview" | "diff" | "score";
type PreviewDocKind = "resume_pdf" | "cover_pdf" | "cover_md";

export interface ReopenSeed {
  company: string;
  role: string;
  jobUrl: string;
  jdText: string;
  nonce: number;
}

interface WorkspaceViewProps {
  settings: AppSettings;
  scanResult: EnvironmentScanResult | null;
  provider: ProviderId;
  onSelectProvider: (next: ProviderId) => void;
  autoSelectedNote: string | null;
  vaultEmpty: boolean;
  reopenSeed: ReopenSeed | null;
  referenceDocs: ReferenceDoc[];
  onVaultRefresh: () => Promise<void>;
  onDraftImportedToVault: (yaml: string) => void;
  onOpenSettings: () => void;
  onStatus: (busy: boolean, text: string) => void;
}

const PROVIDER_LABELS: Record<ProviderId, string> = {
  openwebui: "Open WebUI",
  ollama: "Ollama (Direct)",
  antigravity: "Antigravity (agy)",
  openrouter: "OpenRouter",
};

export function WorkspaceView({
  settings,
  scanResult,
  provider,
  onSelectProvider,
  autoSelectedNote,
  vaultEmpty,
  reopenSeed,
  referenceDocs,
  onVaultRefresh,
  onDraftImportedToVault,
  onOpenSettings,
  onStatus,
}: WorkspaceViewProps) {
  const [company, setCompany] = useState("");
  const [role, setRole] = useState("");
  const [jobUrl, setJobUrl] = useState("");
  const [jdText, setJdText] = useState("");
  const [selectedRefIds, setSelectedRefIds] = useState<string[]>([]);

  const [mode, setMode] = useState<ModeKind>(settings.guardrails.default_mode);
  const [primaryModel, setPrimaryModel] = useState("");
  const [fastModel, setFastModel] = useState("");
  const [modelsByProvider, setModelsByProvider] = useState<Record<string, ModelInfo[]>>({});

  const [running, setRunning] = useState(false);
  const [refreshingModels, setRefreshingModels] = useState(false);
  const [errorMsg, setErrorMsg] = useState<string | null>(null);
  const [rightTab, setRightTab] = useState<RightTab>("preview");
  const [previewDoc, setPreviewDoc] = useState<PreviewDocKind>("resume_pdf");

  const [runResult, setRunResult] = useState<WorkspaceRunResult | null>(null);
  const [qaGapResult, setQaGapResult] = useState<QaGapAnalysisResult | null>(null);
  const [qaAnswers, setQaAnswers] = useState<QaUserAnswer[]>([]);
  const [reviewResult, setReviewResult] = useState<ResumeReviewResult | null>(null);
  const [exportingOverride, setExportingOverride] = useState(false);

  useEffect(() => {
    if (!reopenSeed) return;
    setCompany(reopenSeed.company);
    setRole(reopenSeed.role);
    setJobUrl(reopenSeed.jobUrl);
    setJdText(reopenSeed.jdText);
  }, [reopenSeed]);

  // Sync discovered models from auto-detect into local model cache
  useEffect(() => {
    if (!scanResult) return;
    setModelsByProvider((prev) => {
      const next = { ...prev };
      for (const info of scanResult.providers) {
        if (info.models.length > 0) {
          next[info.provider] = info.models;
        }
      }
      return next;
    });
  }, [scanResult]);

  // Whenever active provider changes (or initial settings arrive), load that provider's saved
  // models, or auto-pick the first detected model if none is saved yet.
  useEffect(() => {
    const prof = settings.providers[provider];
    const detected = scanResult?.providers.find((p) => p.provider === provider);
    const cached = modelsByProvider[provider] ?? detected?.models ?? [];

    const savedPrimary = prof?.primary_model?.trim() ?? "";
    const savedFast = prof?.fast_model?.trim() ?? "";

    setPrimaryModel(savedPrimary || cached[0]?.id || "");
    setFastModel(savedFast);
    setErrorMsg(null);
  }, [provider, settings.providers, scanResult]);

  const detectedInfo: DetectedProviderInfo | undefined = scanResult?.providers.find(
    (p) => p.provider === provider,
  );
  const activeModels = modelsByProvider[provider] ?? detectedInfo?.models ?? [];

  const resumePdfUrl = useMemo(() => {
    if (!runResult?.resume_pdf_base64) return null;
    return base64ToPdfBlobUrl(runResult.resume_pdf_base64);
  }, [runResult?.resume_pdf_base64]);

  const coverPdfUrl = useMemo(() => {
    if (!runResult?.cover_letter_pdf_base64) return null;
    return base64ToPdfBlobUrl(runResult.cover_letter_pdf_base64);
  }, [runResult?.cover_letter_pdf_base64]);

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

  const toggleRef = (id: string) => {
    setSelectedRefIds((prev) =>
      prev.includes(id) ? prev.filter((x) => x !== id) : [...prev, id],
    );
  };

  const handleRefreshModels = async () => {
    const targetProvider = provider;
    setRefreshingModels(true);
    setErrorMsg(null);
    try {
      const list = await providerListModels(targetProvider);
      setModelsByProvider((prev) => ({ ...prev, [targetProvider]: list }));
      if (list.length > 0 && !primaryModel.trim()) {
        setPrimaryModel(list[0].id);
      }
      onStatus(false, `${PROVIDER_LABELS[targetProvider]}: ${list.length} models loaded`);
    } catch (e) {
      setErrorMsg(formatAppError(e));
    } finally {
      setRefreshingModels(false);
    }
  };

  const handleProviderChange = async (nextProvider: ProviderId) => {
    onSelectProvider(nextProvider);
    // Auto-populate models immediately if not yet cached and provider is online/configured
    const existing = modelsByProvider[nextProvider];
    if (!existing || existing.length === 0) {
      const info = scanResult?.providers.find((p) => p.provider === nextProvider);
      if (info && info.status === "online" && info.models.length === 0) {
        try {
          const list = await providerListModels(nextProvider);
          setModelsByProvider((prev) => ({ ...prev, [nextProvider]: list }));
          if (list.length > 0 && !(settings.providers[nextProvider]?.primary_model?.trim())) {
            setPrimaryModel(list[0].id);
          }
        } catch {
          // Status pill already explains auth/offline state
        }
      }
    }
  };

  const handleRun = async () => {
    if (running) return;
    const activeProvider = provider;
    const activePrimary = primaryModel.trim();
    const activeFast = fastModel.trim() || null;

    setErrorMsg(null);
    setRunning(true);
    onStatus(true, `Running ${mode.toUpperCase()} via ${PROVIDER_LABELS[activeProvider]}...`);
    try {
      if (mode === "auto") {
        const res = await workspaceRunAuto({
          company,
          role,
          job_url: jobUrl.trim() || null,
          jd_text: jdText,
          selected_ref_ids: selectedRefIds,
          provider: activeProvider,
          primary_model: activePrimary,
          fast_model: activeFast,
          manual_override: false,
        });
        setRunResult(res);
        setReviewResult(null);
        setQaGapResult(null);
        setRightTab(res.bundle.verification.passed ? "preview" : "diff");
      } else if (mode === "qa") {
        const res = await workspaceRunQaPass1({
          company,
          role,
          jd_text: jdText,
          selected_ref_ids: selectedRefIds,
          provider: activeProvider,
          primary_model: activePrimary,
          fast_model: activeFast,
        });
        setQaGapResult(res);
        setQaAnswers(
          res.questions.map((q) => ({
            question_id: q.id,
            question_text: q.question,
            classification: q.classification,
            target_gap: q.target_gap,
            answer_text: "",
            skipped: false,
            save_to_reference_vault: false,
          })),
        );
        setRightTab("score");
      } else {
        const res = await workspaceRunReview({
          company: company.trim() || null,
          role: role.trim() || null,
          jd_text: jdText.trim() || null,
          selected_ref_ids: selectedRefIds,
          provider: activeProvider,
          primary_model: activePrimary,
          fast_model: activeFast,
        });
        setReviewResult(res);
        setRightTab("score");
      }
      onStatus(false, "Ready");
    } catch (e) {
      setErrorMsg(formatAppError(e));
      onStatus(false, "Error");
    } finally {
      setRunning(false);
    }
  };

  const handleQaSynthesize = async () => {
    if (running) return;
    const activeProvider = provider;
    const activePrimary = primaryModel.trim();
    const activeFast = fastModel.trim() || null;

    setErrorMsg(null);
    setRunning(true);
    onStatus(true, `Synthesizing Pass 2 via ${PROVIDER_LABELS[activeProvider]}...`);
    try {
      const res = await workspaceRunQaPass2({
        company,
        role,
        job_url: jobUrl.trim() || null,
        jd_text: jdText,
        selected_ref_ids: selectedRefIds,
        provider: activeProvider,
        primary_model: activePrimary,
        fast_model: activeFast,
        answers: qaAnswers,
        manual_override: false,
      });
      setRunResult(res);
      setRightTab(res.bundle.verification.passed ? "preview" : "diff");
      onVaultRefresh();
      onStatus(false, "Ready");
    } catch (e) {
      setErrorMsg(formatAppError(e));
      onStatus(false, "Error");
    } finally {
      setRunning(false);
    }
  };

  const handleManualOverrideExport = async () => {
    if (!runResult) return;
    setExportingOverride(true);
    try {
      const exported = await workspaceExportPdfsOverride(
        runResult.bundle.resume,
        runResult.bundle.cover_letter,
        true,
      );
      setRunResult({
        ...runResult,
        resume_pdf_base64: exported.resume_pdf_base64,
        cover_letter_pdf_base64: exported.cover_letter_pdf_base64,
        bundle: {
          ...runResult.bundle,
          resume_pdf: {
            page_count: exported.resume_page_count,
            exceeds_one_page: exported.resume_exceeds_one_page,
            compact_applied: false,
            warnings: [],
          },
          cover_letter_pdf: {
            page_count: exported.cover_letter_page_count,
            exceeds_one_page: false,
            compact_applied: false,
            warnings: [],
          },
        },
      });
      setRightTab("preview");
    } catch (e) {
      setErrorMsg(formatAppError(e));
    } finally {
      setExportingOverride(false);
    }
  };

  const handleKeyDown = (e: React.KeyboardEvent) => {
    if ((e.ctrlKey || e.metaKey) && e.key === "Enter") {
      e.preventDefault();
      handleRun();
    }
  };

  const copyCoverLetter = async () => {
    if (!runResult) return;
    try {
      await navigator.clipboard.writeText(runResult.bundle.cover_letter_markdown);
    } catch {
      await copyToClipboard(runResult.bundle.cover_letter_markdown);
    }
    onStatus(false, "Cover letter copied");
  };

  return (
    <div className="split-workbench" onKeyDown={handleKeyDown}>
      {/* Left Input Pane */}
      <div className="pane-left">
        {vaultEmpty && (
          <OnboardingBar
            onVaultUpdated={onVaultRefresh}
            onDraftImported={onDraftImportedToVault}
            onStatus={onStatus}
          />
        )}
        <div className="field-group">
          <span className="label">Workflow Mode</span>
          <div className="segmented">
            <button
              type="button"
              className={mode === "auto" ? "active" : ""}
              onClick={() => setMode("auto")}
            >
              Auto
            </button>
            <button
              type="button"
              className={mode === "qa" ? "active" : ""}
              onClick={() => setMode("qa")}
            >
              Guided Q&amp;A
            </button>
            <button
              type="button"
              className={mode === "review" ? "active" : ""}
              onClick={() => setMode("review")}
            >
              Review &amp; Score
            </button>
          </div>
        </div>

        <div className="field-row">
          <div className="field-group">
            <label className="label">Company</label>
            <input
              type="text"
              value={company}
              onChange={(e) => setCompany(e.target.value)}
              placeholder="Acme Systems"
            />
          </div>
          <div className="field-group">
            <label className="label">Job Title</label>
            <input
              type="text"
              value={role}
              onChange={(e) => setRole(e.target.value)}
              placeholder="Senior Rust Engineer"
            />
          </div>
        </div>

        <div className="field-group">
          <label className="label">Job URL (optional)</label>
          <input
            type="url"
            value={jobUrl}
            onChange={(e) => setJobUrl(e.target.value)}
            placeholder="https://..."
          />
        </div>

        <div className="field-group">
          <label className="label">
            Job Description {mode === "review" ? "(optional for standalone audit)" : ""}
          </label>
          <textarea
            rows={7}
            value={jdText}
            onChange={(e) => setJdText(e.target.value)}
            placeholder="Paste job description..."
          />
        </div>

        <div className="panel" style={{ display: "flex", flexDirection: "column", gap: 6 }}>
          <div className="label">Reference Docs ({selectedRefIds.length} selected)</div>
          {referenceDocs.length === 0 ? (
            <div className="muted" style={{ fontSize: 12 }}>
              No reference docs in Vault yet.
            </div>
          ) : (
            <div style={{ display: "flex", flexDirection: "column", gap: 4, maxHeight: 100, overflowY: "auto" }}>
              {referenceDocs.map((doc) => (
                <label key={doc.id} className="check-row">
                  <input
                    type="checkbox"
                    checked={selectedRefIds.includes(doc.id)}
                    onChange={() => toggleRef(doc.id)}
                  />
                  <span className="mono badge">{doc.id}</span>
                  <span>{doc.title}</span>
                </label>
              ))}
            </div>
          )}
        </div>

        <div className="panel" style={{ display: "flex", flexDirection: "column", gap: 8 }}>
          <div style={{ display: "flex", justifyContent: "space-between", alignItems: "center", gap: 6 }}>
            <span className="label">Provider &amp; Model Split</span>
            <div style={{ display: "flex", alignItems: "center", gap: 6 }}>
              {detectedInfo && (
                <span className="status-pill" title={detectedInfo.detail}>
                  <span className={`status-dot ${detectedInfo.status}`} />
                  <span>{detectedInfo.status_label}</span>
                </span>
              )}
              <button
                type="button"
                className="btn btn-sm"
                disabled={refreshingModels}
                onClick={handleRefreshModels}
              >
                {refreshingModels ? "..." : "Refresh"}
              </button>
            </div>
          </div>

          {autoSelectedNote && (
            <div className="muted mono" style={{ fontSize: 11 }}>
              {autoSelectedNote}
            </div>
          )}

          {detectedInfo && detectedInfo.status !== "online" && (
            <div style={{ display: "flex", justifyContent: "space-between", alignItems: "center", fontSize: 11.5 }}>
              <span className="muted">{detectedInfo.detail}</span>
              <button type="button" className="btn btn-sm" onClick={onOpenSettings}>
                Settings
              </button>
            </div>
          )}

          <div className="field-group">
            <label className="label">Provider</label>
            <select
              value={provider}
              onChange={(e) => handleProviderChange(e.target.value as ProviderId)}
            >
              <option value="openwebui">Open WebUI</option>
              <option value="ollama">Ollama (Direct)</option>
              <option value="antigravity">Antigravity (agy)</option>
              <option value="openrouter">OpenRouter</option>
            </select>
          </div>

          <div className="field-group">
            <label className="label">Primary Model (Pass 2 / Write)</label>
            <ModelCombobox
              value={primaryModel}
              onChange={setPrimaryModel}
              models={activeModels}
              placeholder="Select or type primary model ID..."
            />
          </div>

          <div className="field-group">
            <label className="label">Fast Model (Optional Pass 1 / Score)</label>
            <ModelCombobox
              value={fastModel}
              onChange={setFastModel}
              models={activeModels}
              placeholder="Defaults to Primary Model"
            />
          </div>
        </div>

        <button
          type="button"
          className="btn btn-primary"
          disabled={running}
          onClick={handleRun}
        >
          {running
            ? "Running..."
            : mode === "auto"
              ? "Generate Tailored Bundle (Ctrl+Enter)"
              : mode === "qa"
                ? "Analyze Gaps — Pass 1 (Ctrl+Enter)"
                : "Run Resume Review & Score (Ctrl+Enter)"}
        </button>

        {errorMsg && <div className="alert-red mono">{errorMsg}</div>}

        {/* Mode B Inline Q&A Form */}
        {mode === "qa" && qaGapResult && (
          <div className="panel" style={{ display: "flex", flexDirection: "column", gap: 10 }}>
            <div style={{ display: "flex", justifyContent: "space-between", alignItems: "center" }}>
              <span className="label">Pass 1 Gap Questions ({qaAnswers.length})</span>
              <span className="badge">Baseline {qaGapResult.before_score.total}/100</span>
            </div>
            {qaAnswers.map((ans, idx) => (
              <div
                key={ans.question_id}
                style={{
                  borderTop: idx > 0 ? "1px solid var(--border)" : "none",
                  paddingTop: idx > 0 ? 8 : 0,
                  display: "flex",
                  flexDirection: "column",
                  gap: 6,
                }}
              >
                <div style={{ display: "flex", justifyContent: "space-between", gap: 6 }}>
                  <span className="mono badge">{ans.question_id}</span>
                  <span className="badge badge-amber">{ans.classification}</span>
                </div>
                <div style={{ fontSize: 12.5, fontWeight: 500 }}>{ans.question_text}</div>
                <textarea
                  rows={2}
                  disabled={ans.skipped}
                  value={ans.answer_text}
                  onChange={(e) => {
                    const next = [...qaAnswers];
                    next[idx] = { ...next[idx], answer_text: e.target.value };
                    setQaAnswers(next);
                  }}
                  placeholder="Enter verified facts/metrics only..."
                />
                <div style={{ display: "flex", justifyContent: "space-between", gap: 8 }}>
                  <label className="check-row">
                    <input
                      type="checkbox"
                      checked={ans.skipped}
                      onChange={(e) => {
                        const next = [...qaAnswers];
                        next[idx] = { ...next[idx], skipped: e.target.checked };
                        setQaAnswers(next);
                      }}
                    />
                    <span>Skip</span>
                  </label>
                  <label className="check-row">
                    <input
                      type="checkbox"
                      disabled={ans.skipped}
                      checked={ans.save_to_reference_vault}
                      onChange={(e) => {
                        const next = [...qaAnswers];
                        next[idx] = { ...next[idx], save_to_reference_vault: e.target.checked };
                        setQaAnswers(next);
                      }}
                    />
                    <span>Save to Reference Vault</span>
                  </label>
                </div>
              </div>
            ))}
            <button
              type="button"
              className="btn btn-primary"
              disabled={running}
              onClick={handleQaSynthesize}
            >
              Synthesize Grounded Resume &amp; Cover Letter (Pass 2)
            </button>
          </div>
        )}
      </div>

      {/* Right Tabbed Results Pane */}
      <div className="pane-right">
        <div className="tab-strip">
          <button
            type="button"
            className={`tab-btn ${rightTab === "preview" ? "active" : ""}`}
            onClick={() => setRightTab("preview")}
          >
            Preview
          </button>
          <button
            type="button"
            className={`tab-btn ${rightTab === "diff" ? "active" : ""}`}
            onClick={() => setRightTab("diff")}
          >
            Diff &amp; Provenance
            {runResult && !runResult.bundle.verification.passed && (
              <span className="badge badge-red" style={{ marginLeft: 6 }}>
                {runResult.bundle.verification.error_count}
              </span>
            )}
          </button>
          <button
            type="button"
            className={`tab-btn ${rightTab === "score" ? "active" : ""}`}
            onClick={() => setRightTab("score")}
          >
            Match Score &amp; Audit
          </button>
        </div>

        <div className="pane-content">
          {rightTab === "preview" && (
            <div style={{ display: "flex", flexDirection: "column", gap: 10, height: "100%" }}>
              {!runResult ? (
                <div className="panel muted">
                  Generate a tailored bundle in Auto or Guided Q&amp;A mode to preview compiled Typst PDFs.
                </div>
              ) : (
                <>
                  <div
                    className="panel"
                    style={{ display: "flex", justifyContent: "space-between", alignItems: "center", gap: 8, flexWrap: "wrap" }}
                  >
                    <div style={{ display: "flex", gap: 6, alignItems: "center" }}>
                      <button
                        type="button"
                        className={`btn btn-sm ${previewDoc === "resume_pdf" ? "btn-primary" : ""}`}
                        onClick={() => setPreviewDoc("resume_pdf")}
                      >
                        Resume PDF
                      </button>
                      <button
                        type="button"
                        className={`btn btn-sm ${previewDoc === "cover_pdf" ? "btn-primary" : ""}`}
                        onClick={() => setPreviewDoc("cover_pdf")}
                      >
                        Cover Letter PDF
                      </button>
                      <button
                        type="button"
                        className={`btn btn-sm ${previewDoc === "cover_md" ? "btn-primary" : ""}`}
                        onClick={() => setPreviewDoc("cover_md")}
                      >
                        Cover Letter Text
                      </button>

                      {runResult.bundle.resume_pdf && (
                        <span
                          className={`badge ${
                            runResult.bundle.resume_pdf.exceeds_one_page ? "badge-amber" : "badge-green"
                          }`}
                        >
                          {runResult.bundle.resume_pdf.page_count} Page
                          {runResult.bundle.resume_pdf.page_count === 1 ? "" : "s"}
                          {runResult.bundle.resume_pdf.exceeds_one_page ? " (Exceeds 1p)" : ""}
                        </span>
                      )}
                    </div>

                    <div style={{ display: "flex", gap: 6 }}>
                      <button type="button" className="btn btn-sm" onClick={copyCoverLetter}>
                        Copy Cover Letter
                      </button>
                      {runResult.bundle.folder_path && (
                        <button
                          type="button"
                          className="btn btn-sm"
                          onClick={() => openOutputFolder(runResult.bundle.folder_path!)}
                        >
                          Open Folder
                        </button>
                      )}
                    </div>
                  </div>

                  {!runResult.resume_pdf_base64 && !runResult.bundle.verification.passed && (
                    <div className="alert-red">
                      PDF compilation was blocked by unresolved verification errors. Inspect the{" "}
                      <strong>Diff &amp; Provenance</strong> tab to review flags or override export.
                    </div>
                  )}

                  {previewDoc === "resume_pdf" && resumePdfUrl && (
                    <iframe title="Resume PDF Preview" className="pdf-frame" src={resumePdfUrl} />
                  )}
                  {previewDoc === "cover_pdf" && coverPdfUrl && (
                    <iframe title="Cover Letter PDF Preview" className="pdf-frame" src={coverPdfUrl} />
                  )}
                  {previewDoc === "cover_md" && (
                    <div className="panel" style={{ whiteSpace: "pre-wrap", fontSize: 13 }}>
                      {runResult.bundle.cover_letter_markdown}
                    </div>
                  )}
                </>
              )}
            </div>
          )}

          {rightTab === "diff" && (
            <DiffProvenancePanel
              report={runResult?.bundle.verification ?? null}
              sourceTexts={runResult?.source_texts ?? {}}
              hasPdfs={Boolean(runResult?.resume_pdf_base64)}
              onManualOverrideExport={handleManualOverrideExport}
              exportingOverride={exportingOverride}
            />
          )}

          {rightTab === "score" && (
            <MatchScorePanel
              beforeScore={runResult?.bundle.before_score ?? qaGapResult?.before_score ?? null}
              afterScore={runResult?.bundle.after_score ?? null}
              reviewResult={reviewResult}
              onLaunchQaFromReview={(gapContext) => {
                setMode("qa");
                if (gapContext && !jdText.includes(gapContext)) {
                  setJdText((prev) => (prev.trim() ? `${prev}\n\nFocus Gap: ${gapContext}` : gapContext));
                }
              }}
            />
          )}
        </div>
      </div>
    </div>
  );
}
