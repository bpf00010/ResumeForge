import { useEffect, useState } from "react";
import { open as openDialog } from "@tauri-apps/plugin-dialog";
import {
  formatAppError,
  providerListModels,
  vaultAiExtract,
  vaultAiFinalize,
} from "../api/tauri";
import type {
  AppSettings,
  EnvironmentScanResult,
  ModelInfo,
  ProviderId,
  VaultClarificationAnswer,
  VaultExtractionDraft,
} from "../api/types";
import { ErrorBanner } from "./ErrorBanner";
import { ModelCombobox } from "./ModelCombobox";

interface VaultImportWizardProps {
  settings: AppSettings;
  scanResult: EnvironmentScanResult | null;
  defaultProvider: ProviderId;
  hasExistingVault: boolean;
  hasPlaceholders?: boolean;
  forceReplaceMode?: boolean;
  onCompleted: () => Promise<void>;
  onCancel: () => void;
  onStatus: (busy: boolean, text: string) => void;
}

export function VaultImportWizard({
  settings,
  scanResult,
  defaultProvider,
  hasExistingVault,
  hasPlaceholders = false,
  forceReplaceMode = false,
  onCompleted,
  onCancel,
  onStatus,
}: VaultImportWizardProps) {
  const [step, setStep] = useState<1 | 2>(1);
  const [provider, setProvider] = useState<ProviderId>(defaultProvider);
  const [model, setModel] = useState("");
  const [models, setModels] = useState<ModelInfo[]>([]);

  const [selectedFilePath, setSelectedFilePath] = useState("");
  const [pastedText, setPastedText] = useState("");
  const [extraNotes, setExtraNotes] = useState("");
  const [mergeWithExisting, setMergeWithExisting] = useState(
    hasExistingVault && !hasPlaceholders && !forceReplaceMode,
  );

  const [draft, setDraft] = useState<VaultExtractionDraft | null>(null);
  const [answers, setAnswers] = useState<VaultClarificationAnswer[]>([]);
  const [busy, setBusy] = useState(false);
  const [errorMsg, setErrorMsg] = useState<string | null>(null);

  useEffect(() => {
    const det = scanResult?.providers.find((p) => p.provider === provider);
    const list = det?.models ?? [];
    setModels(list);
    const saved = settings.providers[provider]?.primary_model?.trim() ?? "";
    setModel(saved || list[0]?.id || "");
  }, [provider, scanResult, settings.providers]);

  const refreshModels = async () => {
    try {
      const list = await providerListModels(provider);
      setModels(list);
      if (list.length > 0 && !model.trim()) setModel(list[0].id);
    } catch (e) {
      setErrorMsg(formatAppError(e));
    }
  };

  const handlePickFile = async () => {
    const selected = await openDialog({
      multiple: false,
      filters: [{ name: "Resume", extensions: ["pdf", "docx", "txt", "md"] }],
    });
    if (selected && typeof selected === "string") {
      setSelectedFilePath(selected);
    }
  };

  const handleExtract = async () => {
    setErrorMsg(null);
    const useFile = selectedFilePath.trim().length > 0;
    const input = useFile ? selectedFilePath.trim() : pastedText.trim();
    if (!input) {
      setErrorMsg("Select a .pdf / .docx / .txt file or paste your resume text.");
      return;
    }
    if (!model.trim()) {
      setErrorMsg("Select or enter a model ID before extracting.");
      return;
    }

    setBusy(true);
    onStatus(true, `Extracting structured Vault via ${provider} (${model})...`);
    try {
      const res = await vaultAiExtract({
        provider,
        model: model.trim(),
        text_or_path: input,
        is_file_path: useFile,
        extra_notes: extraNotes.trim() || null,
        merge_with_existing: mergeWithExisting,
      });
      setDraft(res);
      setAnswers(
        res.clarification_questions.map((q) => ({
          id: q.id,
          question: q.question,
          answer: "",
          skipped: false,
        })),
      );
      setStep(2);
      onStatus(false, "Review follow-up questions or save draft");
    } catch (e) {
      setErrorMsg(formatAppError(e));
      onStatus(false, "Extraction failed");
    } finally {
      setBusy(false);
    }
  };

  const handleFinalize = async (skipAll: boolean) => {
    if (!draft) return;
    setErrorMsg(null);
    setBusy(true);
    onStatus(true, skipAll ? "Saving extracted Vault..." : "Merging answers and saving Vault...");
    try {
      await vaultAiFinalize({
        provider,
        model: model.trim(),
        draft_resume: draft.master_resume,
        draft_bio_markdown: draft.user_bio_markdown,
        answers: skipAll ? [] : answers,
      });
      await onCompleted();
      onStatus(false, "Vault populated");
    } catch (e) {
      setErrorMsg(formatAppError(e));
      onStatus(false, "Finalize failed");
    } finally {
      setBusy(false);
    }
  };

  return (
    <div className="panel" style={{ borderColor: "var(--accent)", display: "flex", flexDirection: "column", gap: 10 }}>
      <div style={{ display: "flex", justifyContent: "space-between", alignItems: "center" }}>
        <div>
          <strong style={{ fontSize: 13 }}>
            AI Vault Builder — {step === 1 ? "Step 1: Feed Your Resume" : "Step 2: Clarify Gaps & Save"}
          </strong>
          <div className="muted" style={{ fontSize: 12 }}>
            {step === 1
              ? "Upload a .pdf, .docx, or .txt resume (or paste text). The LLM extracts verbatim details without inventing placeholders."
              : "Answer only the gaps you want filled, or skip straight to the structured Vault editor."}
          </div>
        </div>
        <button type="button" className="btn btn-sm" onClick={onCancel}>
          Close
        </button>
      </div>

      {errorMsg && <ErrorBanner message={errorMsg} />}

      {step === 1 && (
        <>
          <div className="field-row">
            <div className="field-group">
              <label className="label">Provider</label>
              <select value={provider} onChange={(e) => setProvider(e.target.value as ProviderId)}>
                <option value="openwebui">Open WebUI</option>
                <option value="ollama">Ollama (Direct)</option>
                <option value="antigravity">Antigravity (agy)</option>
                <option value="openrouter">OpenRouter</option>
              </select>
            </div>
            <div className="field-group">
              <div style={{ display: "flex", justifyContent: "space-between" }}>
                <label className="label">Model</label>
                <button type="button" className="btn btn-sm" style={{ padding: "0 6px", fontSize: 10.5 }} onClick={refreshModels}>
                  Refresh
                </button>
              </div>
              <ModelCombobox value={model} onChange={setModel} models={models} />
            </div>
          </div>

          <div className="field-group">
            <label className="label">Resume File (.pdf / .docx / .txt / .md)</label>
            <div style={{ display: "flex", gap: 6 }}>
              <input
                type="text"
                className="mono"
                value={selectedFilePath}
                onChange={(e) => setSelectedFilePath(e.target.value)}
                placeholder="Choose a file or leave blank to paste text below..."
              />
              <button type="button" className="btn btn-sm" onClick={handlePickFile}>
                Browse File
              </button>
              {selectedFilePath && (
                <button type="button" className="btn btn-sm" onClick={() => setSelectedFilePath("")}>
                  Clear
                </button>
              )}
            </div>
          </div>

          <div className="field-group">
            <label className="label">Or Paste Resume Text</label>
            <textarea
              rows={6}
              disabled={selectedFilePath.trim().length > 0}
              value={pastedText}
              onChange={(e) => setPastedText(e.target.value)}
              placeholder="Paste your existing resume text here..."
            />
          </div>

          <div className="field-group">
            <label className="label">Optional Extra Notes / Certifications / Target Roles</label>
            <textarea
              rows={2}
              value={extraNotes}
              onChange={(e) => setExtraNotes(e.target.value)}
              placeholder="Optional: exam codes, expected graduation date, target role focus..."
            />
          </div>

          {hasExistingVault && (
            <div style={{ display: "flex", flexDirection: "column", gap: 4 }}>
              <label className="label">Save Mode (writes directly to master_resume.yaml)</label>
              <div className="segmented">
                <button
                  type="button"
                  className={!mergeWithExisting ? "active" : ""}
                  onClick={() => setMergeWithExisting(false)}
                >
                  Replace Vault Cleanly (Wipes Placeholders)
                </button>
                <button
                  type="button"
                  className={mergeWithExisting ? "active" : ""}
                  onClick={() => setMergeWithExisting(true)}
                >
                  Merge Into Existing Vault
                </button>
              </div>
            </div>
          )}

          <div style={{ display: "flex", justifyContent: "flex-end", gap: 8 }}>
            <button type="button" className="btn btn-primary" disabled={busy} onClick={handleExtract}>
              {busy ? "Extracting..." : "Extract Vault with AI"}
            </button>
          </div>
        </>
      )}

      {step === 2 && draft && (
        <>
          <div style={{ display: "flex", gap: 6, flexWrap: "wrap" }}>
            <span className="badge badge-green">
              {draft.master_resume.basics.name || "Name unset"}
            </span>
            <span className="badge">{draft.master_resume.experience.length} Roles</span>
            <span className="badge">{draft.master_resume.projects.length} Projects</span>
            <span className="badge">{draft.master_resume.education.length} Education</span>
            <span className="badge">{draft.master_resume.certifications.length} Certs</span>
            <span className="badge">{draft.master_resume.skills.length} Skill Groups</span>
          </div>

          {answers.length === 0 ? (
            <div className="panel muted" style={{ fontSize: 12 }}>
              Extraction completed with no missing fields detected. Click Save to populate your Vault.
            </div>
          ) : (
            <div style={{ display: "flex", flexDirection: "column", gap: 8, maxHeight: 340, overflowY: "auto" }}>
              {answers.map((ans, idx) => {
                const qMeta = draft.clarification_questions[idx];
                return (
                  <div
                    key={ans.id}
                    style={{
                      border: "1px solid var(--border)",
                      borderRadius: 3,
                      padding: 8,
                      background: "var(--input-bg)",
                      display: "flex",
                      flexDirection: "column",
                      gap: 5,
                    }}
                  >
                    <div style={{ display: "flex", justifyContent: "space-between", alignItems: "center", gap: 6 }}>
                      <span style={{ fontWeight: 500, fontSize: 12.5 }}>{ans.question}</span>
                      <label className="check-row">
                        <input
                          type="checkbox"
                          checked={ans.skipped}
                          onChange={(e) => {
                            const next = [...answers];
                            next[idx] = { ...ans, skipped: e.target.checked };
                            setAnswers(next);
                          }}
                        />
                        <span>Skip</span>
                      </label>
                    </div>
                    {qMeta?.context && (
                      <div className="muted mono" style={{ fontSize: 11 }}>
                        {qMeta.context}
                      </div>
                    )}
                    <input
                      type="text"
                      disabled={ans.skipped}
                      value={ans.answer}
                      onChange={(e) => {
                        const next = [...answers];
                        next[idx] = { ...ans, answer: e.target.value };
                        setAnswers(next);
                      }}
                      placeholder="Enter real detail or check Skip..."
                    />
                  </div>
                );
              })}
            </div>
          )}

          <div style={{ display: "flex", justifyContent: "space-between", alignItems: "center", gap: 8 }}>
            <button type="button" className="btn btn-sm" disabled={busy} onClick={() => setStep(1)}>
              Back
            </button>
            <div style={{ display: "flex", gap: 8 }}>
              <button
                type="button"
                className="btn btn-sm"
                disabled={busy}
                onClick={() => handleFinalize(true)}
              >
                Skip All &amp; Save Draft Now
              </button>
              <button
                type="button"
                className="btn btn-primary btn-sm"
                disabled={busy}
                onClick={() => handleFinalize(false)}
              >
                {busy ? "Saving..." : "Merge Answers & Save to Vault"}
              </button>
            </div>
          </div>
        </>
      )}
    </div>
  );
}
