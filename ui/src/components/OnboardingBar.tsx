import { useState } from "react";
import { formatAppError, vaultLoadSampleEngineeringVault } from "../api/tauri";

interface OnboardingBarProps {
  onVaultUpdated: () => Promise<void>;
  onStartAiWizard: () => void;
  onStatus: (busy: boolean, text: string) => void;
}

export function OnboardingBar({
  onVaultUpdated,
  onStartAiWizard,
  onStatus,
}: OnboardingBarProps) {
  const [busy, setBusy] = useState(false);
  const [errorMsg, setErrorMsg] = useState<string | null>(null);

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
            Feed your existing resume (.pdf, .docx, or pasted text) to the AI Vault Builder, or load the sample engineering vault.
          </div>
        </div>
        <div style={{ display: "flex", gap: 8 }}>
          <button type="button" className="btn btn-primary btn-sm" disabled={busy} onClick={onStartAiWizard}>
            Setup Vault with AI
          </button>
          <button type="button" className="btn btn-sm" disabled={busy} onClick={handleLoadSample}>
            Load Sample Engineering Vault
          </button>
        </div>
      </div>
      {errorMsg && <div className="alert-red mono">{errorMsg}</div>}
    </div>
  );
}
