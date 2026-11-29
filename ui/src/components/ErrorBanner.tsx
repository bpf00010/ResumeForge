import { useState } from "react";
import { copyToClipboard, getLastLlmErrorLog, openLastLlmErrorLog } from "../api/tauri";

interface ErrorBannerProps {
  message: string;
}

export function ErrorBanner({ message }: ErrorBannerProps) {
  const [copied, setCopied] = useState(false);
  const [logNote, setLogNote] = useState<string | null>(null);

  const handleCopyFullError = async () => {
    setLogNote(null);
    let payload = message;
    try {
      const fullLog = await getLastLlmErrorLog();
      if (fullLog && fullLog.trim().length > 0) {
        payload = `${message}\n\n=== last_llm_error.json ===\n${fullLog}`;
      }
    } catch {
      // No LLM log yet; copy error message directly
    }
    try {
      await navigator.clipboard.writeText(payload);
    } catch {
      await copyToClipboard(payload);
    }
    setCopied(true);
    setTimeout(() => setCopied(false), 1800);
  };

  const handleOpenErrorLog = async () => {
    setLogNote(null);
    try {
      await openLastLlmErrorLog();
    } catch {
      setLogNote("No last_llm_error.json file logged yet.");
    }
  };

  return (
    <div className="alert-red" style={{ display: "flex", flexDirection: "column", gap: 6 }}>
      <div className="mono" style={{ whiteSpace: "pre-wrap", wordBreak: "break-word" }}>
        {message}
      </div>
      <div style={{ display: "flex", alignItems: "center", gap: 6, flexWrap: "wrap" }}>
        <button type="button" className="btn btn-sm" onClick={handleCopyFullError}>
          {copied ? "Copied!" : "Copy Full Error"}
        </button>
        <button type="button" className="btn btn-sm" onClick={handleOpenErrorLog}>
          Open Error Log
        </button>
        {logNote && (
          <span className="muted mono" style={{ fontSize: 11 }}>
            {logNote}
          </span>
        )}
      </div>
    </div>
  );
}
