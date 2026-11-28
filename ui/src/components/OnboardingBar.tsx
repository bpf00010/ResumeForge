import { useState } from "react";
import { open as openDialog } from "@tauri-apps/plugin-dialog";
import {
  formatAppError,
  vaultImportMasterResumeDraft,
  vaultLoadSampleEngineeringVault,
} from "../api/tauri";

interface OnboardingBarProps {
  onVaultUpdated: () => Promise<void>;
  onDraftImported?: (yaml: string) => void;
  onStatus: (busy: boolean, text: string) => void;
}

export function OnboardingBar({
  onVaultUpdated,
  onDraftImported,
  onStatus,
}: OnboardingBarProps) {
  const [busy, setBusy] = useState(false);
  const [errorMsg, setErrorMsg] = useState<string | null>(null);

  const handleImportResume = async () => {
    setErrorMsg(null);
    const selected = await openDialog({
      multiple: false,
      filters: [{ name: "Resume", extensions: ["pdf", "docx", "txt", "md"] }],
    });
    if (!selected || typeof selected !== "string") return;
    setBusy(true);
    onStatus(true, "Extracting resume text into draft YAML...");
    try {
      const res = await vaultImportMasterResumeDraft(selected, true);
      if (onDraftImported) {
        onDraftImported(res.yaml);
      }
      onStatus(false, "Draft YAML ready for review");
    } catch (e) {
      setErrorMsg(formatAppError(e));
      onStatus(false, "Import failed");
    } finally {
      setBusy(false);
    }
  };

  const handleLoadSample = async () => {
    setErrorMsg(null);
    setBusy(true);
    onStatus(true, "Loading sample engineering vault...");
    try {
      await vaultLoadSampleEngineeringVault();
      await onVaultUpdated();
      onStatus(false, "Sample Vault loaded");
    } catch (e) {
      setErrorMsg(formatAppError(e));
      onStatus(false, "Sample load failed");
    } finally {
      setBusy(false);
    }
  };

  return (
    <div
      className="panel"
      style={{
        borderColor: "var(--accent)",
        background: "var(--accent-subtle)",
        display: "flex",
        flexDirection: "column",
        gap: 8,
      }}
    >
      <div style={{ display: "flex", justifyContent: "space-between", alignItems: "center", gap: 10, flexWrap: "wrap" }}>
        <div>
          <div style={{ fontWeight: 600, fontSize: 12.5 }}>
            No Master Resume Found in Vault
          </div>
          <div className="muted" style={{ fontSize: 12 }}>
            Import your existing resume (.pdf, .docx, .txt) to draft master_resume.yaml, or load the sample engineering vault.
          </div>
        </div>
        <div style={{ display: "flex", gap: 8 }}>
          <button type="button" className="btn btn-sm" disabled={busy} onClick={handleImportResume}>
            Import Existing Resume (.pdf / .docx / .txt)
          </button>
          <button type="button" className="btn btn-primary btn-sm" disabled={busy} onClick={handleLoadSample}>
            Load Sample Engineering Vault
          </button>
        </div>
      </div>
      {errorMsg && <div className="alert-red mono">{errorMsg}</div>}
    </div>
  );
}
