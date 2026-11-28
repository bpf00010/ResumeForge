import { useEffect, useState } from "react";
import { open as openDialog } from "@tauri-apps/plugin-dialog";
import {
  formatAppError,
  openOutputFolder,
  vaultDeleteReferenceDoc,
  vaultImportMasterResumeDraft,
  vaultImportReferenceFile,
  vaultSaveMasterResume,
  vaultSaveMasterResumeYaml,
  vaultSaveUserBio,
  vaultUpsertReferenceDoc,
} from "../api/tauri";
import type { MasterResume, ReferenceDoc, VaultSnapshot } from "../api/types";
import { OnboardingBar } from "./OnboardingBar";

type VaultTab = "master" | "bio" | "refs";

interface VaultViewProps {
  vault: VaultSnapshot | null;
  pendingDraftYaml?: string | null;
  onClearPendingDraft?: () => void;
  onRefresh: () => Promise<void>;
  onStatus: (busy: boolean, text: string) => void;
}

export function VaultView({
  vault,
  pendingDraftYaml,
  onClearPendingDraft,
  onRefresh,
  onStatus,
}: VaultViewProps) {
  const [tab, setTab] = useState<VaultTab>("master");
  const [rawYamlMode, setRawYamlMode] = useState(false);
  const [yamlText, setYamlText] = useState("");
  const [resume, setResume] = useState<MasterResume | null>(null);
  const [bioText, setBioText] = useState("");
  const [errorMsg, setErrorMsg] = useState<string | null>(null);

  // Import helper state
  const [showImport, setShowImport] = useState(false);
  const [importText, setImportText] = useState("");
  const [draftYaml, setDraftYaml] = useState<string | null>(null);

  // Reference doc form
  const [refTitle, setRefTitle] = useState("");
  const [refContent, setRefContent] = useState("");
  const [editingRefId, setEditingRefId] = useState<string | null>(null);

  useEffect(() => {
    if (vault) {
      setResume(vault.master_resume);
      setYamlText(vault.master_resume_yaml);
      setBioText(vault.user_bio.raw_markdown);
    }
  }, [vault]);

  useEffect(() => {
    if (pendingDraftYaml) {
      setTab("master");
      setShowImport(true);
      setDraftYaml(pendingDraftYaml);
      onClearPendingDraft?.();
    }
  }, [pendingDraftYaml, onClearPendingDraft]);

  const saveMaster = async () => {
    setErrorMsg(null);
    onStatus(true, "Saving Master Resume...");
    try {
      if (rawYamlMode) {
        await vaultSaveMasterResumeYaml(yamlText);
      } else if (resume) {
        await vaultSaveMasterResume(resume);
      }
      await onRefresh();
      onStatus(false, "Saved Master Resume");
    } catch (e) {
      setErrorMsg(formatAppError(e));
      onStatus(false, "Save failed");
    }
  };

  const saveBio = async () => {
    setErrorMsg(null);
    onStatus(true, "Saving User Bio...");
    try {
      await vaultSaveUserBio(bioText);
      await onRefresh();
      onStatus(false, "Saved User Bio");
    } catch (e) {
      setErrorMsg(formatAppError(e));
      onStatus(false, "Save failed");
    }
  };

  const handleImportFile = async () => {
    setErrorMsg(null);
    const selected = await openDialog({
      multiple: false,
      filters: [{ name: "Resume", extensions: ["pdf", "docx", "txt", "md"] }],
    });
    if (!selected || typeof selected !== "string") return;
    try {
      const res = await vaultImportMasterResumeDraft(selected, true);
      setDraftYaml(res.yaml);
    } catch (e) {
      setErrorMsg(formatAppError(e));
    }
  };

  const handleImportPaste = async () => {
    setErrorMsg(null);
    try {
      const res = await vaultImportMasterResumeDraft(importText, false);
      setDraftYaml(res.yaml);
    } catch (e) {
      setErrorMsg(formatAppError(e));
    }
  };

  const applyDraftYaml = async () => {
    if (!draftYaml) return;
    try {
      await vaultSaveMasterResumeYaml(draftYaml);
      await onRefresh();
      setShowImport(false);
      setDraftYaml(null);
      setImportText("");
      onStatus(false, "Imported draft applied");
    } catch (e) {
      setErrorMsg(formatAppError(e));
    }
  };

  const saveRefDoc = async () => {
    if (!refTitle.trim() || !refContent.trim()) return;
    setErrorMsg(null);
    try {
      await vaultUpsertReferenceDoc({
        id: editingRefId,
        title: refTitle,
        content: refContent,
      });
      setEditingRefId(null);
      setRefTitle("");
      setRefContent("");
      await onRefresh();
      onStatus(false, "Saved Reference Doc");
    } catch (e) {
      setErrorMsg(formatAppError(e));
    }
  };

  const importRefFile = async () => {
    const selected = await openDialog({
      multiple: false,
      filters: [{ name: "Documents", extensions: ["md", "txt", "pdf", "docx"] }],
    });
    if (!selected || typeof selected !== "string") return;
    try {
      await vaultImportReferenceFile(selected);
      await onRefresh();
      onStatus(false, "Reference doc imported");
    } catch (e) {
      setErrorMsg(formatAppError(e));
    }
  };

  const editRef = (doc: ReferenceDoc) => {
    setEditingRefId(doc.id);
    setRefTitle(doc.title);
    setRefContent(doc.content);
  };

  const handleKeyDown = (e: React.KeyboardEvent) => {
    if ((e.ctrlKey || e.metaKey) && e.key.toLowerCase() === "s") {
      e.preventDefault();
      if (tab === "master") saveMaster();
      else if (tab === "bio") saveBio();
      else if (tab === "refs") saveRefDoc();
    }
  };

  if (!vault || !resume) {
    return <div className="scroll-y muted">Loading Vault...</div>;
  }

  return (
    <div style={{ display: "flex", flexDirection: "column", height: "100%" }} onKeyDown={handleKeyDown}>
      <div className="tab-strip" style={{ justifyContent: "space-between" }}>
        <div style={{ display: "flex", gap: 2 }}>
          <button
            type="button"
            className={`tab-btn ${tab === "master" ? "active" : ""}`}
            onClick={() => setTab("master")}
          >
            Master Resume (YAML)
          </button>
          <button
            type="button"
            className={`tab-btn ${tab === "bio" ? "active" : ""}`}
            onClick={() => setTab("bio")}
          >
            User Bio &amp; Style Samples
          </button>
          <button
            type="button"
            className={`tab-btn ${tab === "refs" ? "active" : ""}`}
            onClick={() => setTab("refs")}
          >
            Reference Materials ({vault.reference_docs.length})
          </button>
        </div>
        <button
          type="button"
          className="btn btn-sm"
          style={{ marginBottom: 4 }}
          onClick={() => openOutputFolder(vault.vault_dir)}
        >
          Open Vault Folder
        </button>
      </div>

      <div className="scroll-y" style={{ display: "flex", flexDirection: "column", gap: 12 }}>
        {vault.is_empty && (
          <OnboardingBar
            onVaultUpdated={onRefresh}
            onDraftImported={(yaml) => {
              setTab("master");
              setShowImport(true);
              setDraftYaml(yaml);
            }}
            onStatus={onStatus}
          />
        )}
        {errorMsg && <div className="alert-red mono">{errorMsg}</div>}

        {tab === "master" && (
          <>
            <div className="panel" style={{ display: "flex", justifyContent: "space-between", alignItems: "center" }}>
              <div style={{ display: "flex", gap: 8 }}>
                <button
                  type="button"
                  className={`btn btn-sm ${!rawYamlMode ? "btn-primary" : ""}`}
                  onClick={() => setRawYamlMode(false)}
                >
                  Structured Editor
                </button>
                <button
                  type="button"
                  className={`btn btn-sm ${rawYamlMode ? "btn-primary" : ""}`}
                  onClick={() => setRawYamlMode(true)}
                >
                  Raw YAML
                </button>
                <button
                  type="button"
                  className="btn btn-sm"
                  onClick={() => setShowImport((v) => !v)}
                >
                  Import Resume (.pdf/.docx/text)
                </button>
              </div>
              <button type="button" className="btn btn-primary btn-sm" onClick={saveMaster}>
                Save Master Resume (Ctrl+S)
              </button>
            </div>

            {showImport && (
              <div className="panel" style={{ display: "flex", flexDirection: "column", gap: 8 }}>
                <div style={{ display: "flex", justifyContent: "space-between", alignItems: "center" }}>
                  <span className="label">One-Time Resume Import Helper</span>
                  <button type="button" className="btn btn-sm" onClick={handleImportFile}>
                    Pick .pdf / .docx / .txt File
                  </button>
                </div>
                <textarea
                  rows={5}
                  value={importText}
                  onChange={(e) => setImportText(e.target.value)}
                  placeholder="Or paste raw resume text here..."
                />
                <div style={{ display: "flex", gap: 8 }}>
                  <button type="button" className="btn btn-sm" onClick={handleImportPaste}>
                    Parse Pasted Text to Draft YAML
                  </button>
                </div>
                {draftYaml && (
                  <>
                    <div className="label">Draft YAML Preview (Review IDs before applying)</div>
                    <textarea
                      rows={12}
                      className="mono"
                      value={draftYaml}
                      onChange={(e) => setDraftYaml(e.target.value)}
                    />
                    <button type="button" className="btn btn-primary btn-sm" onClick={applyDraftYaml}>
                      Apply Draft to Master Resume
                    </button>
                  </>
                )}
              </div>
            )}

            {rawYamlMode ? (
              <textarea
                rows={28}
                className="mono"
                value={yamlText}
                onChange={(e) => setYamlText(e.target.value)}
              />
            ) : (
              <div style={{ display: "flex", flexDirection: "column", gap: 12 }}>
                <div className="panel" style={{ display: "flex", flexDirection: "column", gap: 8 }}>
                  <div className="label">Basics</div>
                  <div className="field-row">
                    <input
                      type="text"
                      value={resume.basics.name}
                      onChange={(e) =>
                        setResume({ ...resume, basics: { ...resume.basics, name: e.target.value } })
                      }
                      placeholder="Full Name"
                    />
                    <input
                      type="text"
                      value={resume.basics.headline ?? ""}
                      onChange={(e) =>
                        setResume({
                          ...resume,
                          basics: { ...resume.basics, headline: e.target.value || null },
                        })
                      }
                      placeholder="Headline"
                    />
                  </div>
                  <div className="field-row">
                    <input
                      type="text"
                      value={resume.basics.email ?? ""}
                      onChange={(e) =>
                        setResume({
                          ...resume,
                          basics: { ...resume.basics, email: e.target.value || null },
                        })
                      }
                      placeholder="Email"
                    />
                    <input
                      type="text"
                      value={resume.basics.location ?? ""}
                      onChange={(e) =>
                        setResume({
                          ...resume,
                          basics: { ...resume.basics, location: e.target.value || null },
                        })
                      }
                      placeholder="Location"
                    />
                  </div>
                  <textarea
                    rows={2}
                    value={resume.basics.summary ?? ""}
                    onChange={(e) =>
                      setResume({
                        ...resume,
                        basics: { ...resume.basics, summary: e.target.value || null },
                      })
                    }
                    placeholder="Summary"
                  />
                </div>

                <div className="panel" style={{ display: "flex", flexDirection: "column", gap: 10 }}>
                  <div className="label">Experience Entries (Immutable IDs)</div>
                  {resume.experience.map((exp, ei) => (
                    <div
                      key={exp.id}
                      style={{
                        border: "1px solid var(--border)",
                        padding: 8,
                        borderRadius: 3,
                        display: "flex",
                        flexDirection: "column",
                        gap: 6,
                      }}
                    >
                      <div style={{ display: "flex", gap: 8, alignItems: "center" }}>
                        <span className="mono badge">{exp.id}</span>
                        <input
                          type="text"
                          value={exp.company}
                          onChange={(e) => {
                            const next = [...resume.experience];
                            next[ei] = { ...exp, company: e.target.value };
                            setResume({ ...resume, experience: next });
                          }}
                        />
                        <input
                          type="text"
                          value={exp.title}
                          onChange={(e) => {
                            const next = [...resume.experience];
                            next[ei] = { ...exp, title: e.target.value };
                            setResume({ ...resume, experience: next });
                          }}
                        />
                      </div>
                      {exp.bullets.map((b, bi) => (
                        <div key={b.id} style={{ display: "flex", gap: 6, alignItems: "center" }}>
                          <span className="mono badge">{b.id}</span>
                          <input
                            type="text"
                            value={b.text}
                            onChange={(e) => {
                              const next = [...resume.experience];
                              const bullets = [...exp.bullets];
                              bullets[bi] = { ...b, text: e.target.value };
                              next[ei] = { ...exp, bullets };
                              setResume({ ...resume, experience: next });
                            }}
                          />
                        </div>
                      ))}
                    </div>
                  ))}
                </div>
              </div>
            )}
          </>
        )}

        {tab === "bio" && (
          <>
            <div className="panel" style={{ display: "flex", justifyContent: "space-between", alignItems: "center" }}>
              <span className="label">user_bio.md — Career Context &amp; Writing Style Anchor</span>
              <button type="button" className="btn btn-primary btn-sm" onClick={saveBio}>
                Save User Bio (Ctrl+S)
              </button>
            </div>
            <textarea
              rows={16}
              className="mono"
              value={bioText}
              onChange={(e) => setBioText(e.target.value)}
            />
            <div className="panel">
              <div className="label" style={{ marginBottom: 6 }}>
                Extracted Writing Style Samples ({vault.user_bio.style_samples.length})
              </div>
              {vault.user_bio.style_samples.map((s, i) => (
                <div key={i} style={{ fontSize: 12.5, padding: "4px 0", borderTop: i > 0 ? "1px solid var(--border)" : "none" }}>
                  {s}
                </div>
              ))}
            </div>
          </>
        )}

        {tab === "refs" && (
          <div style={{ display: "grid", gridTemplateColumns: "1fr 1fr", gap: 12 }}>
            <div className="panel" style={{ display: "flex", flexDirection: "column", gap: 8 }}>
              <div style={{ display: "flex", justifyContent: "space-between", alignItems: "center" }}>
                <span className="label">{editingRefId ? `Edit ${editingRefId}` : "New Reference Doc"}</span>
                <button type="button" className="btn btn-sm" onClick={importRefFile}>
                  Import File (.md/.txt/.pdf/.docx)
                </button>
              </div>
              <input
                type="text"
                value={refTitle}
                onChange={(e) => setRefTitle(e.target.value)}
                placeholder="Document title (e.g. AWS Security Cert Notes)"
              />
              <textarea
                rows={12}
                value={refContent}
                onChange={(e) => setRefContent(e.target.value)}
                placeholder="Paste architecture write-up, cert notes, or quantified wins..."
              />
              <div style={{ display: "flex", gap: 8 }}>
                <button type="button" className="btn btn-primary btn-sm" onClick={saveRefDoc}>
                  {editingRefId ? "Update Doc" : "Add to Reference Vault"}
                </button>
                {editingRefId && (
                  <button
                    type="button"
                    className="btn btn-sm"
                    onClick={() => {
                      setEditingRefId(null);
                      setRefTitle("");
                      setRefContent("");
                    }}
                  >
                    Cancel
                  </button>
                )}
              </div>
            </div>

            <div className="panel" style={{ display: "flex", flexDirection: "column", gap: 8 }}>
              <div className="label">Stored Reference Docs</div>
              {vault.reference_docs.length === 0 && (
                <div className="muted">No reference documents yet.</div>
              )}
              {vault.reference_docs.map((doc) => (
                <div
                  key={doc.id}
                  style={{
                    border: "1px solid var(--border)",
                    borderRadius: 3,
                    padding: 8,
                    display: "flex",
                    justifyContent: "space-between",
                    alignItems: "center",
                    gap: 8,
                  }}
                >
                  <div>
                    <div style={{ display: "flex", gap: 6, alignItems: "center" }}>
                      <span className="mono badge">{doc.id}</span>
                      <strong>{doc.title}</strong>
                    </div>
                    <div className="mono muted" style={{ fontSize: 11 }}>
                      {doc.filename} · {doc.word_count} words
                    </div>
                  </div>
                  <div style={{ display: "flex", gap: 4 }}>
                    <button type="button" className="btn btn-sm" onClick={() => editRef(doc)}>
                      Edit
                    </button>
                    <button
                      type="button"
                      className="btn btn-danger btn-sm"
                      onClick={async () => {
                        await vaultDeleteReferenceDoc(doc.id);
                        await onRefresh();
                      }}
                    >
                      Delete
                    </button>
                  </div>
                </div>
              ))}
            </div>
          </div>
        )}
      </div>
    </div>
  );
}
