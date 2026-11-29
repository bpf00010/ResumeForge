import { useCallback, useEffect, useRef, useState } from "react";
import { getVersion } from "@tauri-apps/api/app";
import {
  detectProviders,
  listenProgress,
  settingsGetFull,
  settingsSaveFull,
  vaultGetState,
} from "./api/tauri";
import type {
  EnvironmentScanResult,
  FullSettingsState,
  ProviderId,
  VaultSnapshot,
} from "./api/types";
import { HistoryView } from "./components/HistoryView";
import { SettingsView } from "./components/SettingsView";
import { VaultView } from "./components/VaultView";
import { type ReopenSeed, WorkspaceView } from "./components/WorkspaceView";

type NavView = "workspace" | "vault" | "history" | "settings";

const FALLBACK_SETTINGS_STATE: FullSettingsState = {
  settings: {
    active_provider: "openwebui",
    providers: {
      openwebui: {
        primary_model: "",
        fast_model: "",
        base_url: "http://127.0.0.1:12000",
        endpoint_mode: "api_chat_completions",
        binary_path: null,
      },
      ollama: {
        primary_model: "",
        fast_model: "",
        base_url: "http://127.0.0.1:11434",
        endpoint_mode: "openai_chat_completions",
        binary_path: null,
      },
      antigravity: {
        primary_model: "gemini-2.5-pro",
        fast_model: "gemini-2.5-flash",
        base_url: null,
        endpoint_mode: "api_chat_completions",
        binary_path: null,
      },
      openrouter: {
        primary_model: "",
        fast_model: "",
        base_url: "https://openrouter.ai/api/v1",
        endpoint_mode: "openai_chat_completions",
        binary_path: null,
      },
    },
    guardrails: {
      default_mode: "auto",
      timeout_secs: 90,
      temperature_scoring: 0.1,
      temperature_writing: 0.2,
      max_repair_retries: 1,
      strict_enforcement: true,
      rewrite_ratio_warning_threshold: 0.65,
      cliche_blocklist: [],
    },
    pdf: {
      margin_x_in: 0.65,
      margin_y_in: 0.55,
      font_size_pt: 10.0,
      section_spacing_pt: 11.0,
      one_page_policy: "auto_trim",
      folder_template: "YYYY-MM-DD_{company}_{role}",
    },
    storage: {
      theme: "dark",
      custom_vault_dir: null,
      custom_history_dir: null,
    },
  },
  has_openrouter_key: false,
  has_openwebui_key: false,
  default_cliche_blocklist: [],
  diagnostics: {
    app_version: "",
    db_path: "",
    schema_version: 2,
    vault_dir: "",
    history_dir: "",
    keyring_service: "ResumeForge",
  },
};

export function App() {
  const [nav, setNav] = useState<NavView>("workspace");
  const [settingsState, setSettingsState] = useState<FullSettingsState>(FALLBACK_SETTINGS_STATE);
  const [scanResult, setScanResult] = useState<EnvironmentScanResult | null>(null);
  const [scanning, setScanning] = useState(false);

  const [workspaceProvider, setWorkspaceProvider] = useState<ProviderId>("openwebui");
  const [providerInitialized, setProviderInitialized] = useState(false);
  const [autoSelectedNote, setAutoSelectedNote] = useState<string | null>(null);

  const [vault, setVault] = useState<VaultSnapshot | null>(null);
  const [openAiWizardNonce, setOpenAiWizardNonce] = useState(0);
  const [aiWizardReplaceMode, setAiWizardReplaceMode] = useState(false);
  const [reopenSeed, setReopenSeed] = useState<ReopenSeed | null>(null);

  const [appVersion, setAppVersion] = useState("");
  const [busy, setBusy] = useState(false);
  const [statusText, setStatusText] = useState("Ready");
  const historySearchRef = useRef<HTMLInputElement>(null);

  const refreshVault = useCallback(async () => {
    const v = await vaultGetState();
    setVault(v);
  }, []);

  const runEnvironmentScan = useCallback(async () => {
    setScanning(true);
    try {
      const scan = await detectProviders();
      setScanResult(scan);
      return scan;
    } finally {
      setScanning(false);
    }
  }, []);

  useEffect(() => {
    getVersion().then(setAppVersion).catch(() => {});
    let mounted = true;
    (async () => {
      try {
        const [full, scan] = await Promise.all([
          settingsGetFull(),
          runEnvironmentScan(),
          refreshVault(),
        ]);
        if (!mounted) return;
        setSettingsState(full);

        if (!providerInitialized) {
          const saved = full.settings.active_provider;
          const savedScan = scan?.providers.find((p) => p.provider === saved);
          if (
            savedScan &&
            savedScan.status !== "online" &&
            scan?.recommended_provider &&
            scan.recommended_provider !== saved
          ) {
            setWorkspaceProvider(scan.recommended_provider);
            setAutoSelectedNote(
              `Saved default (${saved}) is ${savedScan.status_label}; surfaced online provider ${scan.recommended_provider}.`,
            );
          } else {
            setWorkspaceProvider(saved);
            setAutoSelectedNote(null);
          }
          setProviderInitialized(true);
        }
      } catch {
        // Initial boot errors surface inline
      }
    })();

    let unlisten: (() => void) | undefined;
    listenProgress((payload) => {
      setStatusText(payload.detail);
      if (payload.stage === "ready_qa" || payload.stage === "done") {
        setBusy(false);
      }
    }).then((fn) => {
      unlisten = fn;
    });

    return () => {
      mounted = false;
      if (unlisten) unlisten();
    };
  }, [providerInitialized, refreshVault, runEnvironmentScan]);

  useEffect(() => {
    document.documentElement.setAttribute("data-theme", settingsState.settings.storage.theme);
  }, [settingsState.settings.storage.theme]);

  // Global keyboard shortcuts: Ctrl+1..4 navigation, Ctrl+F focus History search
  useEffect(() => {
    const onGlobalKeyDown = (e: KeyboardEvent) => {
      if (!(e.ctrlKey || e.metaKey)) return;
      if (e.key === "1") {
        e.preventDefault();
        setNav("workspace");
      } else if (e.key === "2") {
        e.preventDefault();
        setNav("vault");
      } else if (e.key === "3") {
        e.preventDefault();
        setNav("history");
      } else if (e.key === "4") {
        e.preventDefault();
        setNav("settings");
      } else if (e.key.toLowerCase() === "f" && nav === "history") {
        e.preventDefault();
        historySearchRef.current?.focus();
      }
    };
    window.addEventListener("keydown", onGlobalKeyDown);
    return () => window.removeEventListener("keydown", onGlobalKeyDown);
  }, [nav]);

  const toggleTheme = async () => {
    const nextTheme = settingsState.settings.storage.theme === "dark" ? "light" : "dark";
    const updated = await settingsSaveFull({
      ...settingsState.settings,
      storage: { ...settingsState.settings.storage, theme: nextTheme },
    });
    setSettingsState(updated);
  };

  const handleStatus = useCallback((isBusy: boolean, text: string) => {
    setBusy(isBusy);
    setStatusText(text);
  }, []);

  const handleSelectWorkspaceProvider = useCallback((next: ProviderId) => {
    setWorkspaceProvider(next);
    setProviderInitialized(true);
    setAutoSelectedNote(null);
  }, []);

  return (
    <div className="app-shell">
      <aside className="sidebar">
        <div>
          <div className="brand-header">
            <div className="brand-title">ResumeForge</div>
            <div className="brand-sub">
              local-first · v{appVersion || settingsState.diagnostics.app_version || "1.0.0"}
            </div>
          </div>
          <nav className="nav-list">
            <button
              type="button"
              className={`nav-btn ${nav === "workspace" ? "active" : ""}`}
              onClick={() => setNav("workspace")}
            >
              <span>Workspace</span>
              <span className="mono muted" style={{ fontSize: 10 }}>
                ^1
              </span>
            </button>
            <button
              type="button"
              className={`nav-btn ${nav === "vault" ? "active" : ""}`}
              onClick={() => setNav("vault")}
            >
              <span>Vault</span>
              <span className="mono muted" style={{ fontSize: 10 }}>
                ^2
              </span>
            </button>
            <button
              type="button"
              className={`nav-btn ${nav === "history" ? "active" : ""}`}
              onClick={() => setNav("history")}
            >
              <span>History</span>
              <span className="mono muted" style={{ fontSize: 10 }}>
                ^3
              </span>
            </button>
            <button
              type="button"
              className={`nav-btn ${nav === "settings" ? "active" : ""}`}
              onClick={() => setNav("settings")}
            >
              <span>Settings</span>
              <span className="mono muted" style={{ fontSize: 10 }}>
                ^4
              </span>
            </button>
          </nav>
        </div>

        <div className="sidebar-footer">
          <button type="button" className="btn btn-sm" onClick={toggleTheme}>
            Theme: {settingsState.settings.storage.theme === "dark" ? "Dark" : "Light"}
          </button>
        </div>
      </aside>

      <div className="main-area">
        <header className="topbar">
          <span className="topbar-title">{nav}</span>
          <div className="status-bar">
            {(busy || scanning) && <span className="spinner" />}
            <span className="mono">{scanning ? "Scanning local providers..." : statusText}</span>
          </div>
        </header>

        <main style={{ flex: 1, minHeight: 0, overflow: "hidden", display: "flex", flexDirection: "column" }}>
          {nav === "workspace" && (
            <WorkspaceView
              settings={settingsState.settings}
              scanResult={scanResult}
              provider={workspaceProvider}
              onSelectProvider={handleSelectWorkspaceProvider}
              autoSelectedNote={autoSelectedNote}
              vaultEmpty={vault?.is_empty ?? false}
              vaultPlaceholders={vault?.placeholder_warnings ?? []}
              reopenSeed={reopenSeed}
              referenceDocs={vault?.reference_docs ?? []}
              onVaultRefresh={refreshVault}
              onStartAiVaultWizard={() => {
                setAiWizardReplaceMode(true);
                setOpenAiWizardNonce((n) => n + 1);
                setNav("vault");
              }}
              onOpenSettings={() => setNav("settings")}
              onStatus={handleStatus}
            />
          )}
          {nav === "vault" && (
            <VaultView
              vault={vault}
              settings={settingsState.settings}
              scanResult={scanResult}
              activeProvider={workspaceProvider}
              openAiWizardNonce={openAiWizardNonce}
              aiWizardDefaultReplace={aiWizardReplaceMode}
              onRefresh={refreshVault}
              onStatus={handleStatus}
            />
          )}
          {nav === "history" && (
            <HistoryView
              searchInputRef={historySearchRef}
              onReopenInWorkspace={(seed) => {
                setReopenSeed({ ...seed, nonce: Date.now() });
                setNav("workspace");
              }}
              onStatus={handleStatus}
            />
          )}
          {nav === "settings" && (
            <SettingsView
              settingsState={settingsState}
              scanResult={scanResult}
              scanning={scanning}
              onScan={async () => {
                await runEnvironmentScan();
              }}
              onSaved={(next) => {
                setSettingsState(next);
              }}
              onVaultRefresh={refreshVault}
              onStatus={handleStatus}
            />
          )}
        </main>
      </div>
    </div>
  );
}
export default App;
