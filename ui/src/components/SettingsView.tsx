import { useEffect, useMemo, useState } from "react";
import { open as openDialog, save as saveDialog } from "@tauri-apps/plugin-dialog";
import {
  base64ToPdfBlobUrl,
  exportVaultBackup,
  formatAppError,
  importVaultBackup,
  openOutputFolder,
  pdfCompileSamplePreview,
  providerListModels,
  providerTestLive,
  settingsClearSecret,
  settingsSaveFull,
  settingsSaveSecret,
} from "../api/tauri";
import type {
  AppSettings,
  DetectedProviderInfo,
  EnvironmentScanResult,
  FullSettingsState,
  LiveTestResult,
  ModelInfo,
  ProviderId,
  ProviderProfile,
  SamplePdfPreviewResult,
} from "../api/types";
import { ErrorBanner } from "./ErrorBanner";
import { ModelCombobox } from "./ModelCombobox";

type SettingsTab = "providers" | "guardrails" | "pdf" | "storage";

interface SettingsViewProps {
  settingsState: FullSettingsState;
  scanResult: EnvironmentScanResult | null;
  scanning: boolean;
  onScan: () => Promise<void>;
  onSaved: (next: FullSettingsState) => void;
  onVaultRefresh: () => Promise<void>;
  onStatus: (busy: boolean, text: string) => void;
}

const PROVIDER_ORDER: Array<{ id: ProviderId; title: string; subtitle: string }> = [
  {
    id: "openwebui",
    title: "Open WebUI",
    subtitle: "Local web UI server (probes saved URL and ports 12000, 8080, 3000)",
  },
  {
    id: "ollama",
    title: "Ollama (Direct)",
    subtitle: "Local Ollama daemon (/api/version & /v1/chat/completions, no key required)",
  },
  {
    id: "antigravity",
    title: "Antigravity (agy)",
    subtitle: "Local headless CLI (agy -p ...)",
  },
  {
    id: "openrouter",
    title: "OpenRouter",
    subtitle: "Cloud router API (Bearer key stored in Windows Credential Manager)",
  },
];

export function SettingsView({
  settingsState,
  scanResult,
  scanning,
  onScan,
  onSaved,
  onVaultRefresh,
  onStatus,
}: SettingsViewProps) {
  const [tab, setTab] = useState<SettingsTab>("providers");
  const [draft, setDraft] = useState<AppSettings>(settingsState.settings);
  const [openrouterKeyInput, setOpenrouterKeyInput] = useState("");
  const [openwebuiKeyInput, setOpenwebuiKeyInput] = useState("");
  const [newClicheInput, setNewClicheInput] = useState("");

  const [modelsByProvider, setModelsByProvider] = useState<Record<string, ModelInfo[]>>({});
  const [liveTests, setLiveTests] = useState<Record<string, LiveTestResult>>({});
  const [samplePreview, setSamplePreview] = useState<SamplePdfPreviewResult | null>(null);
  const [compilingPreview, setCompilingPreview] = useState(false);
  const [backupMessage, setBackupMessage] = useState<string | null>(null);
  const [errorMsg, setErrorMsg] = useState<string | null>(null);

  useEffect(() => {
    setDraft(settingsState.settings);
  }, [settingsState.settings]);

  useEffect(() => {
    if (!scanResult) return;
    setModelsByProvider((prev) => {
      const next = { ...prev };
      for (const p of scanResult.providers) {
        if (p.models.length > 0) {
          next[p.provider] = p.models;
        }
      }
      return next;
    });
  }, [scanResult]);

  const samplePdfUrl = useMemo(() => {
    if (!samplePreview?.pdf_base64) return null;
    return base64ToPdfBlobUrl(samplePreview.pdf_base64);
  }, [samplePreview?.pdf_base64]);

  useEffect(() => {
    return () => {
      if (samplePdfUrl) URL.revokeObjectURL(samplePdfUrl);
    };
  }, [samplePdfUrl]);

  const cachedModelCount = useMemo(() => {
    return Object.values(modelsByProvider).reduce((sum, list) => sum + list.length, 0);
  }, [modelsByProvider]);

  const updateProfile = (id: ProviderId, patch: Partial<ProviderProfile>) => {
    setDraft((prev) => ({
      ...prev,
      providers: {
        ...prev.providers,
        [id]: {
          ...prev.providers[id],
          ...patch,
        },
      },
    }));
  };

  const saveSettings = async (overrideDraft?: AppSettings) => {
    setErrorMsg(null);
    onStatus(true, "Saving settings...");
    try {
      const next = await settingsSaveFull(overrideDraft ?? draft);
      onSaved(next);
      await onVaultRefresh();
      onStatus(false, "Settings saved");
    } catch (e) {
      setErrorMsg(formatAppError(e));
      onStatus(false, "Save failed");
    }
  };

  const saveSecret = async (provider: ProviderId, rawKey: string) => {
    if (!rawKey.trim()) return;
    setErrorMsg(null);
    onStatus(true, `Saving ${provider} key to Windows Credential Manager...`);
    try {
      const next = await settingsSaveSecret(provider, rawKey);
      onSaved(next);
      if (provider === "openrouter") setOpenrouterKeyInput("");
      if (provider === "openwebui") setOpenwebuiKeyInput("");
      onStatus(false, "Credential saved");
      await onScan();
    } catch (e) {
      setErrorMsg(formatAppError(e));
      onStatus(false, "Key save failed");
    }
  };

  const clearSecret = async (provider: ProviderId) => {
    setErrorMsg(null);
    try {
      const next = await settingsClearSecret(provider);
      onSaved(next);
      onStatus(false, "Credential cleared");
      await onScan();
    } catch (e) {
      setErrorMsg(formatAppError(e));
    }
  };

  const refreshModels = async (provider: ProviderId) => {
    setErrorMsg(null);
    const prof = draft.providers[provider];
    const override = provider === "antigravity" ? prof?.binary_path : prof?.base_url;
    onStatus(true, `Fetching models for ${provider}...`);
    try {
      const list = await providerListModels(provider, override);
      setModelsByProvider((prev) => ({ ...prev, [provider]: list }));
      onStatus(false, `${provider}: ${list.length} models`);
    } catch (e) {
      setErrorMsg(formatAppError(e));
      onStatus(false, "Model refresh failed");
    }
  };

  const runLiveTest = async (provider: ProviderId) => {
    setErrorMsg(null);
    const prof = draft.providers[provider];
    const override = provider === "antigravity" ? prof?.binary_path : prof?.base_url;
    const model = prof?.fast_model?.trim() || prof?.primary_model?.trim() || "";
    onStatus(true, `Sending 5-token ping to ${provider}...`);
    try {
      const res = await providerTestLive(provider, model, override);
      setLiveTests((prev) => ({ ...prev, [provider]: res }));
      onStatus(false, res.ok ? `${provider} live OK (${res.latency_ms}ms)` : `${provider} ping failed`);
    } catch (e) {
      setErrorMsg(formatAppError(e));
      onStatus(false, "Live test failed");
    }
  };

  const handleCompileSamplePreview = async () => {
    setErrorMsg(null);
    setCompilingPreview(true);
    try {
      const res = await pdfCompileSamplePreview(draft.pdf);
      setSamplePreview(res);
      onStatus(false, `Sample compiled (${res.page_count} page${res.page_count === 1 ? "" : "s"})`);
    } catch (e) {
      setErrorMsg(formatAppError(e));
    } finally {
      setCompilingPreview(false);
    }
  };

  const handleExportBackup = async () => {
    setErrorMsg(null);
    setBackupMessage(null);
    const dest = await saveDialog({
      defaultPath: "ResumeForge_Vault_Backup.zip",
      filters: [{ name: "Zip Archive", extensions: ["zip"] }],
    });
    if (!dest) return;
    onStatus(true, "Exporting portable Vault backup...");
    try {
      const summary = await exportVaultBackup(dest);
      setBackupMessage(
        `Exported ${summary.included_files.length} files (${summary.reference_doc_count} ref docs) to ${summary.archive_path}. Credential Manager keys were excluded.`,
      );
      onStatus(false, "Backup exported");
    } catch (e) {
      setErrorMsg(formatAppError(e));
      onStatus(false, "Export failed");
    }
  };

  const handleRestoreBackup = async () => {
    setErrorMsg(null);
    setBackupMessage(null);
    const src = await openDialog({
      multiple: false,
      filters: [{ name: "Zip Archive", extensions: ["zip"] }],
    });
    if (!src || typeof src !== "string") return;
    onStatus(true, "Restoring Vault backup...");
    try {
      const summary = await importVaultBackup(src);
      await onVaultRefresh();
      setBackupMessage(
        `Restored ${summary.included_files.length} files (${summary.reference_doc_count} ref docs) from backup.`,
      );
      onStatus(false, "Backup restored");
    } catch (e) {
      setErrorMsg(formatAppError(e));
      onStatus(false, "Restore failed");
    }
  };

  const handleKeyDown = (e: React.KeyboardEvent) => {
    if ((e.ctrlKey || e.metaKey) && e.key.toLowerCase() === "s") {
      e.preventDefault();
      saveSettings();
    }
  };

  const detectedMap = useMemo(() => {
    const map: Record<string, DetectedProviderInfo> = {};
    for (const p of scanResult?.providers ?? []) {
      map[p.provider] = p;
    }
    return map;
  }, [scanResult]);

  return (
    <div style={{ display: "flex", flexDirection: "column", height: "100%", flex: 1, minHeight: 0, overflow: "hidden" }} onKeyDown={handleKeyDown}>
      <div className="tab-strip" style={{ justifyContent: "space-between" }}>
        <div style={{ display: "flex", gap: 2 }}>
          <button
            type="button"
            className={`tab-btn ${tab === "providers" ? "active" : ""}`}
            onClick={() => setTab("providers")}
          >
            Providers &amp; Auto-Detect
          </button>
          <button
            type="button"
            className={`tab-btn ${tab === "guardrails" ? "active" : ""}`}
            onClick={() => setTab("guardrails")}
          >
            Generation &amp; Guardrails
          </button>
          <button
            type="button"
            className={`tab-btn ${tab === "pdf" ? "active" : ""}`}
            onClick={() => setTab("pdf")}
          >
            PDF &amp; Document Output
          </button>
          <button
            type="button"
            className={`tab-btn ${tab === "storage" ? "active" : ""}`}
            onClick={() => setTab("storage")}
          >
            Storage &amp; Interface
          </button>
        </div>
        <button
          type="button"
          className="btn btn-primary btn-sm"
          style={{ marginBottom: 4 }}
          onClick={() => saveSettings()}
        >
          Save Settings (Ctrl+S)
        </button>
      </div>

      <div className="scroll-y" style={{ display: "flex", flexDirection: "column", gap: 12 }}>
        {errorMsg && <ErrorBanner message={errorMsg} />}

        {/* TAB 1: PROVIDERS & AUTO-DETECT */}
        {tab === "providers" && (
          <div style={{ display: "flex", flexDirection: "column", gap: 12, maxWidth: 960 }}>
            <div
              className="panel"
              style={{ display: "flex", justifyContent: "space-between", alignItems: "center", gap: 12, flexWrap: "wrap" }}
            >
              <div style={{ display: "flex", alignItems: "center", gap: 10 }}>
                <button
                  type="button"
                  className="btn btn-primary btn-sm"
                  disabled={scanning}
                  onClick={onScan}
                >
                  {scanning ? "Scanning..." : "Scan Local Environment"}
                </button>
                <span className="mono muted" style={{ fontSize: 11.5 }}>
                  {scanResult
                    ? `Last scanned: ${new Date(scanResult.scanned_at).toLocaleTimeString()}`
                    : "Not scanned yet"}
                </span>
              </div>

              <div style={{ display: "flex", alignItems: "center", gap: 8 }}>
                <span className="label">Global Default Provider</span>
                <select
                  style={{ width: 180 }}
                  value={draft.active_provider}
                  onChange={(e) =>
                    setDraft((prev) => ({
                      ...prev,
                      active_provider: e.target.value as ProviderId,
                    }))
                  }
                >
                  <option value="openwebui">Open WebUI</option>
                  <option value="ollama">Ollama (Direct)</option>
                  <option value="antigravity">Antigravity (agy)</option>
                  <option value="openrouter">OpenRouter</option>
                </select>
              </div>
            </div>

            {PROVIDER_ORDER.map(({ id, title, subtitle }) => {
              const prof = draft.providers[id];
              const det = detectedMap[id];
              const models = modelsByProvider[id] ?? det?.models ?? [];
              const live = liveTests[id];
              const savedTarget = id === "antigravity" ? prof?.binary_path ?? "" : prof?.base_url ?? "";
              const canUseDetected =
                Boolean(det?.detected_endpoint) && det!.detected_endpoint !== savedTarget;

              const hasKey =
                id === "openrouter"
                  ? settingsState.has_openrouter_key
                  : id === "openwebui"
                    ? settingsState.has_openwebui_key
                    : false;

              return (
                <div key={id} className="panel" style={{ display: "flex", flexDirection: "column", gap: 10 }}>
                  <div style={{ display: "flex", justifyContent: "space-between", alignItems: "flex-start", gap: 10, flexWrap: "wrap" }}>
                    <div>
                      <div style={{ display: "flex", alignItems: "center", gap: 8 }}>
                        <strong style={{ fontSize: 13.5 }}>{title}</strong>
                        {det && (
                          <span className="status-pill" title={det.detail}>
                            <span className={`status-dot ${det.status}`} />
                            <span>{det.status_label}</span>
                          </span>
                        )}
                        {det?.version && <span className="mono badge">v{det.version}</span>}
                      </div>
                      <div className="muted" style={{ fontSize: 12 }}>
                        {subtitle}
                      </div>
                    </div>

                    <div style={{ display: "flex", gap: 6 }}>
                      <button type="button" className="btn btn-sm" onClick={() => refreshModels(id)}>
                        Refresh Models
                      </button>
                      <button type="button" className="btn btn-sm" onClick={() => runLiveTest(id)}>
                        Test Live Completion
                      </button>
                    </div>
                  </div>

                  {/* Endpoint or CLI Path */}
                  <div className="field-row">
                    <div className="field-group">
                      <label className="label">
                        {id === "antigravity" ? "agy CLI Binary Path (blank = auto-detect)" : "Base URL"}
                      </label>
                      <div style={{ display: "flex", gap: 6 }}>
                        <input
                          type="text"
                          className="mono"
                          value={savedTarget}
                          onChange={(e) => {
                            if (id === "antigravity") {
                              updateProfile(id, { binary_path: e.target.value || null });
                            } else {
                              updateProfile(id, { base_url: e.target.value || null });
                            }
                          }}
                          placeholder={id === "antigravity" ? "agy" : "http://127.0.0.1:..."}
                        />
                        {canUseDetected && (
                          <button
                            type="button"
                            className="btn btn-sm"
                            style={{ whiteSpace: "nowrap" }}
                            onClick={() => {
                              if (id === "antigravity") {
                                updateProfile(id, { binary_path: det!.detected_endpoint });
                              } else {
                                updateProfile(id, { base_url: det!.detected_endpoint });
                              }
                            }}
                          >
                            Use Detected
                          </button>
                        )}
                      </div>
                    </div>

                    {id === "openwebui" ? (
                      <div className="field-group">
                        <label className="label">Completion Endpoint Mode</label>
                        <select
                          value={prof?.endpoint_mode ?? "api_chat_completions"}
                          onChange={(e) =>
                            updateProfile(id, {
                              endpoint_mode: e.target.value as ProviderProfile["endpoint_mode"],
                            })
                          }
                        >
                          <option value="api_chat_completions">/api/chat/completions</option>
                          <option value="openai_chat_completions">/openai/chat/completions</option>
                        </select>
                      </div>
                    ) : (
                      <div className="field-group">
                        <label className="label">Auto-Detect Detail</label>
                        <div className="mono muted" style={{ fontSize: 11.5, paddingTop: 6 }}>
                          {det?.detail ?? "Not probed yet"}
                        </div>
                      </div>
                    )}
                  </div>

                  {/* Credential Manager Key Controls for OpenRouter & OpenWebUI */}
                  {(id === "openrouter" || id === "openwebui") && (
                    <div className="field-group">
                      <div style={{ display: "flex", alignItems: "center", gap: 8 }}>
                        <label className="label">
                          API Key ({id === "openrouter" ? "Required" : "Optional Bearer Token"})
                        </label>
                        <span className={`badge ${hasKey ? "badge-green" : id === "openrouter" ? "badge-amber" : ""}`}>
                          {hasKey ? "Saved in Credential Manager" : "Not Set"}
                        </span>
                      </div>
                      <div style={{ display: "flex", gap: 6 }}>
                        <input
                          type="password"
                          className="mono"
                          value={id === "openrouter" ? openrouterKeyInput : openwebuiKeyInput}
                          onChange={(e) =>
                            id === "openrouter"
                              ? setOpenrouterKeyInput(e.target.value)
                              : setOpenwebuiKeyInput(e.target.value)
                          }
                          placeholder={
                            hasKey
                              ? "Enter new secret to replace stored Credential Manager token..."
                              : "Paste API key..."
                          }
                        />
                        <button
                          type="button"
                          className="btn btn-sm"
                          onClick={() =>
                            saveSecret(id, id === "openrouter" ? openrouterKeyInput : openwebuiKeyInput)
                          }
                        >
                          Save Key
                        </button>
                        {hasKey && (
                          <button
                            type="button"
                            className="btn btn-danger btn-sm"
                            onClick={() => clearSecret(id)}
                          >
                            Clear Key
                          </button>
                        )}
                      </div>
                    </div>
                  )}

                  {/* Default Primary & Fast Models */}
                  <div className="field-row">
                    <div className="field-group">
                      <label className="label">Default Primary Model (Pass 2 / Write)</label>
                      <ModelCombobox
                        value={prof?.primary_model ?? ""}
                        onChange={(val) => updateProfile(id, { primary_model: val })}
                        models={models}
                        placeholder="Select or type primary model..."
                      />
                    </div>
                    <div className="field-group">
                      <label className="label">Default Fast Model (Pass 1 / Score)</label>
                      <ModelCombobox
                        value={prof?.fast_model ?? ""}
                        onChange={(val) => updateProfile(id, { fast_model: val })}
                        models={models}
                        placeholder="Optional fast model..."
                      />
                    </div>
                  </div>

                  {live && (
                    <div
                      className={live.ok ? "panel" : "alert-red"}
                      style={{ borderColor: live.ok ? "var(--green)" : "var(--red)" }}
                    >
                      <span className={`badge ${live.ok ? "badge-green" : "badge-red"}`} style={{ marginRight: 8 }}>
                        {live.ok ? "LIVE OK" : "LIVE FAIL"}
                      </span>
                      <span className="mono" style={{ fontSize: 11.5 }}>
                        {live.message}
                        {live.output_preview ? ` — Reply: "${live.output_preview}"` : ""}
                      </span>
                    </div>
                  )}
                </div>
              );
            })}
          </div>
        )}

        {/* TAB 2: GENERATION & GUARDRAILS */}
        {tab === "guardrails" && (
          <div style={{ display: "flex", flexDirection: "column", gap: 12, maxWidth: 880 }}>
            <div className="panel" style={{ display: "flex", flexDirection: "column", gap: 10 }}>
              <div className="label">Execution &amp; Sampling Defaults</div>
              <div className="field-row">
                <div className="field-group">
                  <label className="label">Default Workflow Mode</label>
                  <select
                    value={draft.guardrails.default_mode}
                    onChange={(e) =>
                      setDraft((prev) => ({
                        ...prev,
                        guardrails: {
                          ...prev.guardrails,
                          default_mode: e.target.value as "auto" | "qa" | "review",
                        },
                      }))
                    }
                  >
                    <option value="auto">Auto Generate</option>
                    <option value="qa">Guided Q&amp;A</option>
                    <option value="review">Review &amp; Score</option>
                  </select>
                </div>
                <div className="field-group">
                  <label className="label">Request Timeout (seconds)</label>
                  <input
                    type="text"
                    className="mono"
                    value={String(draft.guardrails.timeout_secs)}
                    onChange={(e) => {
                      const n = parseInt(e.target.value, 10);
                      if (!Number.isNaN(n)) {
                        setDraft((prev) => ({
                          ...prev,
                          guardrails: { ...prev.guardrails, timeout_secs: Math.max(5, n) },
                        }));
                      }
                    }}
                  />
                </div>
              </div>

              <div className="field-row">
                <div className="field-group">
                  <label className="label">Temperature (Scoring / Pass 1)</label>
                  <input
                    type="text"
                    className="mono"
                    value={String(draft.guardrails.temperature_scoring)}
                    onChange={(e) => {
                      const f = parseFloat(e.target.value);
                      if (!Number.isNaN(f)) {
                        setDraft((prev) => ({
                          ...prev,
                          guardrails: { ...prev.guardrails, temperature_scoring: f },
                        }));
                      }
                    }}
                  />
                </div>
                <div className="field-group">
                  <label className="label">Temperature (Writing / Pass 2)</label>
                  <input
                    type="text"
                    className="mono"
                    value={String(draft.guardrails.temperature_writing)}
                    onChange={(e) => {
                      const f = parseFloat(e.target.value);
                      if (!Number.isNaN(f)) {
                        setDraft((prev) => ({
                          ...prev,
                          guardrails: { ...prev.guardrails, temperature_writing: f },
                        }));
                      }
                    }}
                  />
                </div>
              </div>

              <div className="field-row">
                <div className="field-group">
                  <label className="label">Max Auto-Repair Retries</label>
                  <input
                    type="text"
                    className="mono"
                    value={String(draft.guardrails.max_repair_retries)}
                    onChange={(e) => {
                      const n = parseInt(e.target.value, 10);
                      if (!Number.isNaN(n)) {
                        setDraft((prev) => ({
                          ...prev,
                          guardrails: { ...prev.guardrails, max_repair_retries: Math.max(0, Math.min(3, n)) },
                        }));
                      }
                    }}
                  />
                </div>
                <div className="field-group">
                  <label className="label">
                    Rewrite-Ratio Warning Threshold ({Math.round(draft.guardrails.rewrite_ratio_warning_threshold * 100)}%)
                  </label>
                  <input
                    type="range"
                    min="0.30"
                    max="0.95"
                    step="0.05"
                    value={draft.guardrails.rewrite_ratio_warning_threshold}
                    onChange={(e) =>
                      setDraft((prev) => ({
                        ...prev,
                        guardrails: {
                          ...prev.guardrails,
                          rewrite_ratio_warning_threshold: parseFloat(e.target.value),
                        },
                      }))
                    }
                  />
                </div>
              </div>

              <label className="check-row">
                <input
                  type="checkbox"
                  checked={draft.guardrails.strict_enforcement}
                  onChange={(e) =>
                    setDraft((prev) => ({
                      ...prev,
                      guardrails: { ...prev.guardrails, strict_enforcement: e.target.checked },
                    }))
                  }
                />
                <span>
                  Strict Anti-Hallucination &amp; Voice Gate (block PDF export on unresolved errors until manual override)
                </span>
              </label>
            </div>

            <div className="panel" style={{ display: "flex", flexDirection: "column", gap: 10 }}>
              <div style={{ display: "flex", justifyContent: "space-between", alignItems: "center" }}>
                <span className="label">
                  Banned AI-Jargon Blocklist ({draft.guardrails.cliche_blocklist.length} phrases)
                </span>
                <button
                  type="button"
                  className="btn btn-sm"
                  onClick={() =>
                    setDraft((prev) => ({
                      ...prev,
                      guardrails: {
                        ...prev.guardrails,
                        cliche_blocklist: [...settingsState.default_cliche_blocklist],
                      },
                    }))
                  }
                >
                  Reset to Defaults
                </button>
              </div>
              <div className="muted" style={{ fontSize: 12 }}>
                Phrases appearing verbatim in your own Master Resume or User Bio are automatically allowlisted.
              </div>
              <div style={{ display: "flex", gap: 6 }}>
                <input
                  type="text"
                  className="mono"
                  value={newClicheInput}
                  onChange={(e) => setNewClicheInput(e.target.value)}
                  placeholder="Add banned phrase..."
                  onKeyDown={(e) => {
                    if (e.key === "Enter" && newClicheInput.trim()) {
                      e.preventDefault();
                      const val = newClicheInput.trim().toLowerCase();
                      if (!draft.guardrails.cliche_blocklist.includes(val)) {
                        setDraft((prev) => ({
                          ...prev,
                          guardrails: {
                            ...prev.guardrails,
                            cliche_blocklist: [...prev.guardrails.cliche_blocklist, val],
                          },
                        }));
                      }
                      setNewClicheInput("");
                    }
                  }}
                />
                <button
                  type="button"
                  className="btn btn-sm"
                  onClick={() => {
                    const val = newClicheInput.trim().toLowerCase();
                    if (!val) return;
                    if (!draft.guardrails.cliche_blocklist.includes(val)) {
                      setDraft((prev) => ({
                        ...prev,
                        guardrails: {
                          ...prev.guardrails,
                          cliche_blocklist: [...prev.guardrails.cliche_blocklist, val],
                        },
                      }));
                    }
                    setNewClicheInput("");
                  }}
                >
                  Add Phrase
                </button>
              </div>
              <div style={{ display: "flex", flexWrap: "wrap", gap: 6 }}>
                {draft.guardrails.cliche_blocklist.map((phrase) => (
                  <span key={phrase} className="tag-chip">
                    <span>{phrase}</span>
                    <button
                      type="button"
                      title="Remove"
                      onClick={() =>
                        setDraft((prev) => ({
                          ...prev,
                          guardrails: {
                            ...prev.guardrails,
                            cliche_blocklist: prev.guardrails.cliche_blocklist.filter((p) => p !== phrase),
                          },
                        }))
                      }
                    >
                      x
                    </button>
                  </span>
                ))}
              </div>
            </div>
          </div>
        )}

        {/* TAB 3: PDF & DOCUMENT OUTPUT */}
        {tab === "pdf" && (
          <div style={{ display: "grid", gridTemplateColumns: "380px 1fr", gap: 12, height: "100%" }}>
            <div className="panel" style={{ display: "flex", flexDirection: "column", gap: 10, alignSelf: "start" }}>
              <div className="label">Typst Layout &amp; Output Options</div>
              <div className="field-row">
                <div className="field-group">
                  <label className="label">Horizontal Margin (in)</label>
                  <input
                    type="text"
                    className="mono"
                    value={String(draft.pdf.margin_x_in)}
                    onChange={(e) => {
                      const f = parseFloat(e.target.value);
                      if (!Number.isNaN(f)) {
                        setDraft((prev) => ({ ...prev, pdf: { ...prev.pdf, margin_x_in: f } }));
                      }
                    }}
                  />
                </div>
                <div className="field-group">
                  <label className="label">Vertical Margin (in)</label>
                  <input
                    type="text"
                    className="mono"
                    value={String(draft.pdf.margin_y_in)}
                    onChange={(e) => {
                      const f = parseFloat(e.target.value);
                      if (!Number.isNaN(f)) {
                        setDraft((prev) => ({ ...prev, pdf: { ...prev.pdf, margin_y_in: f } }));
                      }
                    }}
                  />
                </div>
              </div>

              <div className="field-row">
                <div className="field-group">
                  <label className="label">Base Font Size (pt)</label>
                  <input
                    type="text"
                    className="mono"
                    value={String(draft.pdf.font_size_pt)}
                    onChange={(e) => {
                      const f = parseFloat(e.target.value);
                      if (!Number.isNaN(f)) {
                        setDraft((prev) => ({ ...prev, pdf: { ...prev.pdf, font_size_pt: f } }));
                      }
                    }}
                  />
                </div>
                <div className="field-group">
                  <label className="label">Section Spacing (pt)</label>
                  <input
                    type="text"
                    className="mono"
                    value={String(draft.pdf.section_spacing_pt)}
                    onChange={(e) => {
                      const f = parseFloat(e.target.value);
                      if (!Number.isNaN(f)) {
                        setDraft((prev) => ({ ...prev, pdf: { ...prev.pdf, section_spacing_pt: f } }));
                      }
                    }}
                  />
                </div>
              </div>

              <div className="field-group">
                <label className="label">Strict 1-Page Enforcement</label>
                <select
                  value={draft.pdf.one_page_policy}
                  onChange={(e) =>
                    setDraft((prev) => ({
                      ...prev,
                      pdf: { ...prev.pdf, one_page_policy: e.target.value as "warn" | "auto_trim" },
                    }))
                  }
                >
                  <option value="auto_trim">Auto-Trim Pass (compact layout retry on overflow)</option>
                  <option value="warn">Warn Only (keep standard spacing)</option>
                </select>
              </div>

              <div className="field-group">
                <label className="label">Output Folder Naming Template</label>
                <input
                  type="text"
                  className="mono"
                  value={draft.pdf.folder_template}
                  onChange={(e) =>
                    setDraft((prev) => ({
                      ...prev,
                      pdf: { ...prev.pdf, folder_template: e.target.value },
                    }))
                  }
                />
              </div>

              <button
                type="button"
                className="btn btn-primary"
                disabled={compilingPreview}
                onClick={handleCompileSamplePreview}
              >
                {compilingPreview ? "Compiling Typst..." : "Compile Sample Preview"}
              </button>

              {samplePreview && (
                <div style={{ display: "flex", gap: 6, flexWrap: "wrap" }}>
                  <span className={`badge ${samplePreview.exceeds_one_page ? "badge-amber" : "badge-green"}`}>
                    {samplePreview.page_count} Page{samplePreview.page_count === 1 ? "" : "s"}
                  </span>
                  {samplePreview.compact_applied && <span className="badge">Compact Applied</span>}
                </div>
              )}
            </div>

            <div className="panel" style={{ display: "flex", flexDirection: "column", minHeight: 540 }}>
              {samplePdfUrl ? (
                <iframe title="Typst Sample Preview" className="pdf-frame" src={samplePdfUrl} />
              ) : (
                <div className="muted">
                  Click &quot;Compile Sample Preview&quot; to test your Master Resume against the bundled Typst template and layout parameters.
                </div>
              )}
            </div>
          </div>
        )}

        {/* TAB 4: STORAGE & INTERFACE */}
        {tab === "storage" && (
          <div style={{ display: "flex", flexDirection: "column", gap: 12, maxWidth: 880 }}>
            <div className="panel" style={{ display: "flex", flexDirection: "column", gap: 10 }}>
              <div className="label">Interface Theme</div>
              <div style={{ display: "flex", gap: 8 }}>
                <button
                  type="button"
                  className={`btn btn-sm ${draft.storage.theme === "dark" ? "btn-primary" : ""}`}
                  onClick={() => {
                    const next = { ...draft, storage: { ...draft.storage, theme: "dark" as const } };
                    setDraft(next);
                    saveSettings(next);
                  }}
                >
                  Dark (#111214)
                </button>
                <button
                  type="button"
                  className={`btn btn-sm ${draft.storage.theme === "light" ? "btn-primary" : ""}`}
                  onClick={() => {
                    const next = { ...draft, storage: { ...draft.storage, theme: "light" as const } };
                    setDraft(next);
                    saveSettings(next);
                  }}
                >
                  Light (#FAFAFA)
                </button>
              </div>
            </div>

            <div className="panel" style={{ display: "flex", flexDirection: "column", gap: 10 }}>
              <div className="label">Vault &amp; History Directories</div>
              <div className="field-group">
                <label className="label">Custom Vault Directory (blank = %APPDATA%\ResumeForge\vault)</label>
                <div style={{ display: "flex", gap: 6 }}>
                  <input
                    type="text"
                    className="mono"
                    value={draft.storage.custom_vault_dir ?? ""}
                    onChange={(e) =>
                      setDraft((prev) => ({
                        ...prev,
                        storage: { ...prev.storage, custom_vault_dir: e.target.value || null },
                      }))
                    }
                    placeholder={settingsState.diagnostics.vault_dir}
                  />
                  <button
                    type="button"
                    className="btn btn-sm"
                    onClick={() => openOutputFolder(settingsState.diagnostics.vault_dir)}
                  >
                    Open Folder
                  </button>
                </div>
              </div>

              <div className="field-group">
                <label className="label">Custom History Directory (blank = ~/ResumeForge/history)</label>
                <div style={{ display: "flex", gap: 6 }}>
                  <input
                    type="text"
                    className="mono"
                    value={draft.storage.custom_history_dir ?? ""}
                    onChange={(e) =>
                      setDraft((prev) => ({
                        ...prev,
                        storage: { ...prev.storage, custom_history_dir: e.target.value || null },
                      }))
                    }
                    placeholder={settingsState.diagnostics.history_dir}
                  />
                  <button
                    type="button"
                    className="btn btn-sm"
                    onClick={() => openOutputFolder(settingsState.diagnostics.history_dir)}
                  >
                    Open Folder
                  </button>
                </div>
              </div>
            </div>

            <div className="panel" style={{ display: "flex", flexDirection: "column", gap: 10 }}>
              <div className="label">Vault Backup &amp; Restore (.zip)</div>
              <div className="muted" style={{ fontSize: 12 }}>
                Exports master_resume.yaml, user_bio.md, reference documents, and a consistent SQLite snapshot via rusqlite::backup. API keys in Windows Credential Manager are never exported.
              </div>
              <div style={{ display: "flex", gap: 8 }}>
                <button type="button" className="btn btn-primary btn-sm" onClick={handleExportBackup}>
                  Export Backup (.zip)
                </button>
                <button type="button" className="btn btn-sm" onClick={handleRestoreBackup}>
                  Restore Backup (.zip)
                </button>
              </div>
              {backupMessage && (
                <div className="panel mono" style={{ borderColor: "var(--green)", fontSize: 11.5 }}>
                  {backupMessage}
                </div>
              )}
            </div>

            <div className="panel" style={{ display: "flex", flexDirection: "column", gap: 6 }}>
              <div className="label">Runtime Diagnostics</div>
              <div className="mono" style={{ fontSize: 12 }}>
                App Version: v{settingsState.diagnostics.app_version || "..."}
              </div>
              <div className="mono" style={{ fontSize: 12 }}>
                SQLite DB: {settingsState.diagnostics.db_path}
              </div>
              <div className="mono" style={{ fontSize: 12 }}>
                Schema Version: v{settingsState.diagnostics.schema_version}
              </div>
              <div className="mono" style={{ fontSize: 12 }}>
                Active Vault Dir: {settingsState.diagnostics.vault_dir}
              </div>
              <div className="mono" style={{ fontSize: 12 }}>
                Active History Dir: {settingsState.diagnostics.history_dir}
              </div>
              <div className="mono" style={{ fontSize: 12 }}>
                Keyring Service: {settingsState.diagnostics.keyring_service} (OpenRouter:{" "}
                {settingsState.has_openrouter_key ? "present" : "unset"}, OpenWebUI:{" "}
                {settingsState.has_openwebui_key ? "present" : "unset"})
              </div>
              <div className="mono" style={{ fontSize: 12 }}>
                Cached Discovered Models: {cachedModelCount}
              </div>
            </div>
          </div>
        )}
      </div>
    </div>
  );
}
