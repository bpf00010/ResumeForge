import { useEffect, useMemo, useState } from "react";
import { open as openDialog } from "@tauri-apps/plugin-dialog";
import {
  base64ToPdfBlobUrl,
  formatAppError,
  openOutputFolder,
  vaultDeleteReferenceDoc,
  vaultImportReferenceFile,
  vaultPreviewMasterPdf,
  vaultSaveMasterResume,
  vaultSaveMasterResumeYaml,
  vaultSaveUserBio,
  vaultUpsertReferenceDoc,
} from "../api/tauri";
import type {
  AppSettings,
  EnvironmentScanResult,
  MasterResume,
  ProviderId,
  ReferenceDoc,
  SamplePdfPreviewResult,
  VaultSnapshot,
} from "../api/types";
import { ErrorBanner } from "./ErrorBanner";
import { OnboardingBar } from "./OnboardingBar";
import { VaultImportWizard } from "./VaultImportWizard";

type VaultTab = "structured" | "bio" | "refs" | "raw_yaml";

interface VaultViewProps {
  vault: VaultSnapshot | null;
  settings: AppSettings;
  scanResult: EnvironmentScanResult | null;
  activeProvider: ProviderId;
  openAiWizardNonce: number;
  aiWizardDefaultReplace?: boolean;
  onRefresh: () => Promise<void>;
  onStatus: (busy: boolean, text: string) => void;
}

function CollapsibleSection({
  title,
  count,
  defaultOpen = true,
  action,
  children,
}: {
  title: string;
  count?: number;
  defaultOpen?: boolean;
  action?: React.ReactNode;
  children: React.ReactNode;
}) {
  const [open, setOpen] = useState(defaultOpen);
  return (
    <div className="panel" style={{ display: "flex", flexDirection: "column", gap: 8 }}>
      <div style={{ display: "flex", justifyContent: "space-between", alignItems: "center", gap: 8 }}>
        <button
          type="button"
          onClick={() => setOpen((v) => !v)}
          style={{
            background: "transparent",
            border: "none",
            color: "var(--text)",
            padding: 0,
            cursor: "pointer",
            display: "flex",
            alignItems: "center",
            gap: 8,
            fontWeight: 600,
            fontSize: 12.5,
          }}
        >
          <span className="mono muted" style={{ fontSize: 11 }}>
            {open ? "[-]" : "[+]"}
          </span>
          <span>{title}</span>
          {count !== undefined && <span className="badge">{count}</span>}
        </button>
        {action}
      </div>
      {open && children}
    </div>
  );
}

export function VaultView({
  vault,
  settings,
  scanResult,
  activeProvider,
  openAiWizardNonce,
  aiWizardDefaultReplace = false,
  onRefresh,
  onStatus,
}: VaultViewProps) {
  const [tab, setTab] = useState<VaultTab>("structured");
  const [yamlText, setYamlText] = useState("");
  const [resume, setResume] = useState<MasterResume | null>(null);
  const [bioText, setBioText] = useState("");
  const [errorMsg, setErrorMsg] = useState<string | null>(null);

  const [showAiWizard, setShowAiWizard] = useState(false);
  const [wizardReplaceMode, setWizardReplaceMode] = useState(aiWizardDefaultReplace);
  const [pdfPreview, setPdfPreview] = useState<SamplePdfPreviewResult | null>(null);
  const [previewLoading, setPreviewLoading] = useState(false);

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
    if (openAiWizardNonce > 0) {
      setTab("structured");
      setWizardReplaceMode(aiWizardDefaultReplace);
      setShowAiWizard(true);
    }
  }, [openAiWizardNonce, aiWizardDefaultReplace]);

  const previewPdfUrl = useMemo(() => {
    if (!pdfPreview?.pdf_base64) return null;
    return base64ToPdfBlobUrl(pdfPreview.pdf_base64);
  }, [pdfPreview?.pdf_base64]);

  useEffect(() => {
    return () => {
      if (previewPdfUrl) URL.revokeObjectURL(previewPdfUrl);
    };
  }, [previewPdfUrl]);

  const saveMaster = async () => {
    setErrorMsg(null);
    onStatus(true, "Saving Master Resume...");
    try {
      if (tab === "raw_yaml") {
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

  const handlePreviewPdf = async () => {
    if (!resume) return;
    setErrorMsg(null);
    setPreviewLoading(true);
    try {
      const res = await vaultPreviewMasterPdf(resume);
      setPdfPreview(res);
      onStatus(false, `Vault PDF compiled (${res.page_count}p)`);
    } catch (e) {
      setErrorMsg(formatAppError(e));
    } finally {
      setPreviewLoading(false);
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
      if (tab === "structured" || tab === "raw_yaml") saveMaster();
      else if (tab === "bio") saveBio();
      else if (tab === "refs") saveRefDoc();
    }
  };

  if (!vault || !resume) {
    return <div className="scroll-y muted">Loading Vault...</div>;
  }

  return (
    <div style={{ display: "flex", flexDirection: "column", height: "100%", flex: 1, minHeight: 0, overflow: "hidden" }} onKeyDown={handleKeyDown}>
      <div className="tab-strip" style={{ justifyContent: "space-between", flexWrap: "wrap", gap: 6 }}>
        <div style={{ display: "flex", gap: 2 }}>
          <button
            type="button"
            className={`tab-btn ${tab === "structured" ? "active" : ""}`}
            onClick={() => setTab("structured")}
          >
            Structured Vault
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
          <button
            type="button"
            className={`tab-btn ${tab === "raw_yaml" ? "active" : ""}`}
            onClick={() => setTab("raw_yaml")}
          >
            Advanced: Raw YAML
          </button>
        </div>

        <div style={{ display: "flex", gap: 6, marginBottom: 4 }}>
          <button
            type="button"
            className="btn btn-sm"
            style={{ borderColor: "var(--accent)", color: "var(--accent)" }}
            onClick={() => {
              setTab("structured");
              setWizardReplaceMode(true);
              setShowAiWizard((v) => !v);
            }}
          >
            {showAiWizard ? "Hide AI Wizard" : "Replace / Re-Import Resume with AI"}
          </button>
          <button
            type="button"
            className="btn btn-sm"
            disabled={previewLoading}
            onClick={handlePreviewPdf}
          >
            {previewLoading ? "Rendering..." : "Preview Master Resume PDF"}
          </button>
          <button
            type="button"
            className="btn btn-sm"
            onClick={() => openOutputFolder(vault.vault_dir)}
          >
            Open Vault Folder
          </button>
          {(tab === "structured" || tab === "raw_yaml") && (
            <button type="button" className="btn btn-primary btn-sm" onClick={saveMaster}>
              Save Vault (Ctrl+S)
            </button>
          )}
        </div>
      </div>

      <div
        style={{
          flex: 1,
          minHeight: 0,
          display: "grid",
          gridTemplateColumns: previewPdfUrl ? "1fr 480px" : "1fr",
        }}
      >
        <div className="scroll-y" style={{ display: "flex", flexDirection: "column", gap: 12 }}>
          {vault.is_empty && !showAiWizard && (
            <OnboardingBar
              onVaultUpdated={onRefresh}
              onStartAiWizard={() => {
                setTab("structured");
                setShowAiWizard(true);
              }}
              onStatus={onStatus}
            />
          )}

          {(vault.placeholder_warnings?.length ?? 0) > 0 && !showAiWizard && (
            <div className="alert-red" style={{ display: "flex", justifyContent: "space-between", alignItems: "center", gap: 10 }}>
              <div style={{ fontSize: 12 }}>
                <strong>Broken importer placeholders detected in Vault:</strong>{" "}
                <span className="mono">{vault.placeholder_warnings!.slice(0, 3).join("; ")}</span>
              </div>
              <button
                type="button"
                className="btn btn-primary btn-sm"
                onClick={() => {
                  setTab("structured");
                  setWizardReplaceMode(true);
                  setShowAiWizard(true);
                }}
              >
                Replace / Re-Import Resume with AI
              </button>
            </div>
          )}

          {showAiWizard && (
            <VaultImportWizard
              settings={settings}
              scanResult={scanResult}
              defaultProvider={activeProvider}
              hasExistingVault={!vault.is_empty}
              hasPlaceholders={(vault.placeholder_warnings?.length ?? 0) > 0}
              forceReplaceMode={wizardReplaceMode}
              onCompleted={async () => {
                await onRefresh();
                setShowAiWizard(false);
                setTab("structured");
              }}
              onCancel={() => setShowAiWizard(false)}
              onStatus={onStatus}
            />
          )}

          {errorMsg && <ErrorBanner message={errorMsg} />}

          {/* TAB 1: STRUCTURED VAULT */}
          {tab === "structured" && (
            <>
              <CollapsibleSection title="Contact & Identity" defaultOpen={true}>
                <div className="field-row">
                  <div className="field-group">
                    <label className="label">Full Name</label>
                    <input
                      type="text"
                      value={resume.basics.name}
                      onChange={(e) =>
                        setResume({ ...resume, basics: { ...resume.basics, name: e.target.value } })
                      }
                      placeholder="Jordan Mercer"
                    />
                  </div>
                  <div className="field-group">
                    <label className="label">Headline (optional)</label>
                    <input
                      type="text"
                      value={resume.basics.headline ?? ""}
                      onChange={(e) =>
                        setResume({
                          ...resume,
                          basics: { ...resume.basics, headline: e.target.value || null },
                        })
                      }
                      placeholder="Systems & Platform Engineer"
                    />
                  </div>
                </div>
                <div className="field-row">
                  <div className="field-group">
                    <label className="label">Email</label>
                    <input
                      type="text"
                      value={resume.basics.email ?? ""}
                      onChange={(e) =>
                        setResume({
                          ...resume,
                          basics: { ...resume.basics, email: e.target.value || null },
                        })
                      }
                    />
                  </div>
                  <div className="field-group">
                    <label className="label">Phone</label>
                    <input
                      type="text"
                      value={resume.basics.phone ?? ""}
                      onChange={(e) =>
                        setResume({
                          ...resume,
                          basics: { ...resume.basics, phone: e.target.value || null },
                        })
                      }
                    />
                  </div>
                </div>
                <div className="field-row">
                  <div className="field-group">
                    <label className="label">Location (City, ST)</label>
                    <input
                      type="text"
                      value={resume.basics.location ?? ""}
                      onChange={(e) =>
                        setResume({
                          ...resume,
                          basics: { ...resume.basics, location: e.target.value || null },
                        })
                      }
                    />
                  </div>
                  <div className="field-group">
                    <label className="label">LinkedIn</label>
                    <input
                      type="text"
                      value={resume.basics.linkedin ?? ""}
                      onChange={(e) =>
                        setResume({
                          ...resume,
                          basics: { ...resume.basics, linkedin: e.target.value || null },
                        })
                      }
                    />
                  </div>
                </div>
                <div className="field-row">
                  <div className="field-group">
                    <label className="label">GitHub</label>
                    <input
                      type="text"
                      value={resume.basics.github ?? ""}
                      onChange={(e) =>
                        setResume({
                          ...resume,
                          basics: { ...resume.basics, github: e.target.value || null },
                        })
                      }
                    />
                  </div>
                  <div className="field-group">
                    <label className="label">Portfolio / Website</label>
                    <input
                      type="text"
                      value={resume.basics.website ?? ""}
                      onChange={(e) =>
                        setResume({
                          ...resume,
                          basics: { ...resume.basics, website: e.target.value || null },
                        })
                      }
                    />
                  </div>
                </div>
                <div className="field-row">
                  <div className="field-group">
                    <label className="label">Work Authorization (optional)</label>
                    <input
                      type="text"
                      value={resume.basics.work_authorization ?? ""}
                      onChange={(e) =>
                        setResume({
                          ...resume,
                          basics: {
                            ...resume.basics,
                            work_authorization: e.target.value || null,
                          },
                        })
                      }
                    />
                  </div>
                  <div className="field-group">
                    <label className="label">Security Clearance (optional)</label>
                    <input
                      type="text"
                      value={resume.basics.clearance ?? ""}
                      onChange={(e) =>
                        setResume({
                          ...resume,
                          basics: { ...resume.basics, clearance: e.target.value || null },
                        })
                      }
                    />
                  </div>
                </div>
              </CollapsibleSection>

              <CollapsibleSection title="Summary (sum_01)" defaultOpen={true}>
                <textarea
                  rows={3}
                  value={resume.basics.summary ?? ""}
                  onChange={(e) =>
                    setResume({
                      ...resume,
                      basics: { ...resume.basics, summary: e.target.value || null },
                    })
                  }
                  placeholder="Optional concise professional summary..."
                />
              </CollapsibleSection>

              <CollapsibleSection
                title="Experience"
                count={resume.experience.length}
                defaultOpen={true}
                action={
                  <button
                    type="button"
                    className="btn btn-sm"
                    onClick={() => {
                      const idx = resume.experience.length + 1;
                      const id = `exp_${String(idx).padStart(2, "0")}`;
                      setResume({
                        ...resume,
                        experience: [
                          ...resume.experience,
                          {
                            id,
                            company: "",
                            title: "",
                            location: null,
                            employment_type: null,
                            start_date: "",
                            end_date: null,
                            is_current: false,
                            bullets: [{ id: `${id}_b1`, text: "", tags: [] }],
                          },
                        ],
                      });
                    }}
                  >
                    + Add Role
                  </button>
                }
              >
                {resume.experience.map((exp, ei) => (
                  <div
                    key={exp.id || ei}
                    style={{
                      border: "1px solid var(--border)",
                      padding: 8,
                      borderRadius: 3,
                      display: "flex",
                      flexDirection: "column",
                      gap: 6,
                    }}
                  >
                    <div style={{ display: "flex", gap: 6, alignItems: "center" }}>
                      <span className="mono badge">{exp.id}</span>
                      <input
                        type="text"
                        value={exp.company}
                        placeholder="Company"
                        onChange={(e) => {
                          const next = [...resume.experience];
                          next[ei] = { ...exp, company: e.target.value };
                          setResume({ ...resume, experience: next });
                        }}
                      />
                      <input
                        type="text"
                        value={exp.title}
                        placeholder="Job Title"
                        onChange={(e) => {
                          const next = [...resume.experience];
                          next[ei] = { ...exp, title: e.target.value };
                          setResume({ ...resume, experience: next });
                        }}
                      />
                      <button
                        type="button"
                        className="btn btn-danger btn-sm"
                        onClick={() =>
                          setResume({
                            ...resume,
                            experience: resume.experience.filter((_, i) => i !== ei),
                          })
                        }
                      >
                        Remove
                      </button>
                    </div>
                    <div style={{ display: "grid", gridTemplateColumns: "1fr 1fr 1fr auto", gap: 6, alignItems: "center" }}>
                      <input
                        type="text"
                        value={exp.location ?? ""}
                        placeholder="Location (City, ST)"
                        onChange={(e) => {
                          const next = [...resume.experience];
                          next[ei] = { ...exp, location: e.target.value || null };
                          setResume({ ...resume, experience: next });
                        }}
                      />
                      <input
                        type="text"
                        value={exp.start_date}
                        placeholder="Start (e.g. May 2024)"
                        onChange={(e) => {
                          const next = [...resume.experience];
                          next[ei] = { ...exp, start_date: e.target.value };
                          setResume({ ...resume, experience: next });
                        }}
                      />
                      <input
                        type="text"
                        value={exp.end_date ?? ""}
                        placeholder="End (or Present)"
                        onChange={(e) => {
                          const next = [...resume.experience];
                          next[ei] = { ...exp, end_date: e.target.value || null };
                          setResume({ ...resume, experience: next });
                        }}
                      />
                      <label className="check-row">
                        <input
                          type="checkbox"
                          checked={Boolean(exp.is_current)}
                          onChange={(e) => {
                            const next = [...resume.experience];
                            next[ei] = { ...exp, is_current: e.target.checked };
                            setResume({ ...resume, experience: next });
                          }}
                        />
                        <span>Current</span>
                      </label>
                    </div>
                    {exp.bullets.map((b, bi) => (
                      <div key={b.id || bi} style={{ display: "flex", gap: 6, alignItems: "center" }}>
                        <span className="mono badge">{b.id}</span>
                        <input
                          type="text"
                          value={b.text}
                          placeholder="Verified accomplishment bullet..."
                          onChange={(e) => {
                            const next = [...resume.experience];
                            const bullets = [...exp.bullets];
                            bullets[bi] = { ...b, text: e.target.value };
                            next[ei] = { ...exp, bullets };
                            setResume({ ...resume, experience: next });
                          }}
                        />
                        <button
                          type="button"
                          className="btn btn-sm"
                          onClick={() => {
                            const next = [...resume.experience];
                            next[ei] = {
                              ...exp,
                              bullets: exp.bullets.filter((_, i) => i !== bi),
                            };
                            setResume({ ...resume, experience: next });
                          }}
                        >
                          x
                        </button>
                      </div>
                    ))}
                    <div>
                      <button
                        type="button"
                        className="btn btn-sm"
                        onClick={() => {
                          const next = [...resume.experience];
                          const bId = `${exp.id}_b${exp.bullets.length + 1}`;
                          next[ei] = {
                            ...exp,
                            bullets: [...exp.bullets, { id: bId, text: "", tags: [] }],
                          };
                          setResume({ ...resume, experience: next });
                        }}
                      >
                        + Add Bullet
                      </button>
                    </div>
                  </div>
                ))}
              </CollapsibleSection>

              <CollapsibleSection
                title="Projects"
                count={resume.projects.length}
                defaultOpen={resume.projects.length > 0}
                action={
                  <button
                    type="button"
                    className="btn btn-sm"
                    onClick={() => {
                      const idx = resume.projects.length + 1;
                      const id = `proj_${String(idx).padStart(2, "0")}`;
                      setResume({
                        ...resume,
                        projects: [
                          ...resume.projects,
                          {
                            id,
                            name: "",
                            subtitle_or_role: null,
                            url: null,
                            technologies: [],
                            start_date: null,
                            end_date: null,
                            bullets: [{ id: `${id}_b1`, text: "", tags: [] }],
                          },
                        ],
                      });
                    }}
                  >
                    + Add Project
                  </button>
                }
              >
                {resume.projects.map((proj, pi) => (
                  <div
                    key={proj.id || pi}
                    style={{
                      border: "1px solid var(--border)",
                      padding: 8,
                      borderRadius: 3,
                      display: "flex",
                      flexDirection: "column",
                      gap: 6,
                    }}
                  >
                    <div style={{ display: "flex", gap: 6, alignItems: "center" }}>
                      <span className="mono badge">{proj.id}</span>
                      <input
                        type="text"
                        value={proj.name}
                        placeholder="Project Name"
                        onChange={(e) => {
                          const next = [...resume.projects];
                          next[pi] = { ...proj, name: e.target.value };
                          setResume({ ...resume, projects: next });
                        }}
                      />
                      <input
                        type="text"
                        value={proj.technologies.join(", ")}
                        placeholder="Tech stack (comma-separated)"
                        onChange={(e) => {
                          const next = [...resume.projects];
                          next[pi] = {
                            ...proj,
                            technologies: e.target.value
                              .split(",")
                              .map((s) => s.trim())
                              .filter(Boolean),
                          };
                          setResume({ ...resume, projects: next });
                        }}
                      />
                      <button
                        type="button"
                        className="btn btn-danger btn-sm"
                        onClick={() =>
                          setResume({
                            ...resume,
                            projects: resume.projects.filter((_, i) => i !== pi),
                          })
                        }
                      >
                        Remove
                      </button>
                    </div>
                    {proj.bullets.map((b, bi) => (
                      <div key={b.id || bi} style={{ display: "flex", gap: 6, alignItems: "center" }}>
                        <span className="mono badge">{b.id}</span>
                        <input
                          type="text"
                          value={b.text}
                          onChange={(e) => {
                            const next = [...resume.projects];
                            const bullets = [...proj.bullets];
                            bullets[bi] = { ...b, text: e.target.value };
                            next[pi] = { ...proj, bullets };
                            setResume({ ...resume, projects: next });
                          }}
                        />
                      </div>
                    ))}
                  </div>
                ))}
              </CollapsibleSection>

              <CollapsibleSection
                title="Education"
                count={resume.education.length}
                defaultOpen={true}
                action={
                  <button
                    type="button"
                    className="btn btn-sm"
                    onClick={() => {
                      const idx = resume.education.length + 1;
                      setResume({
                        ...resume,
                        education: [
                          ...resume.education,
                          {
                            id: `edu_${String(idx).padStart(2, "0")}`,
                            institution: "",
                            degree: "",
                            field: null,
                            location: null,
                            start_date: null,
                            end_date: null,
                            gpa: null,
                            honors_or_coursework: [],
                          },
                        ],
                      });
                    }}
                  >
                    + Add Education
                  </button>
                }
              >
                {resume.education.map((edu, ei) => (
                  <div
                    key={edu.id || ei}
                    style={{
                      border: "1px solid var(--border)",
                      padding: 8,
                      borderRadius: 3,
                      display: "flex",
                      flexDirection: "column",
                      gap: 6,
                    }}
                  >
                    <div style={{ display: "flex", gap: 6, alignItems: "center" }}>
                      <span className="mono badge">{edu.id}</span>
                      <input
                        type="text"
                        value={edu.institution}
                        placeholder="Institution"
                        onChange={(e) => {
                          const next = [...resume.education];
                          next[ei] = { ...edu, institution: e.target.value };
                          setResume({ ...resume, education: next });
                        }}
                      />
                      <input
                        type="text"
                        value={edu.degree}
                        placeholder="Degree (e.g. B.S.)"
                        onChange={(e) => {
                          const next = [...resume.education];
                          next[ei] = { ...edu, degree: e.target.value };
                          setResume({ ...resume, education: next });
                        }}
                      />
                      <input
                        type="text"
                        value={edu.field ?? ""}
                        placeholder="Field of Study"
                        onChange={(e) => {
                          const next = [...resume.education];
                          next[ei] = { ...edu, field: e.target.value || null };
                          setResume({ ...resume, education: next });
                        }}
                      />
                      <button
                        type="button"
                        className="btn btn-danger btn-sm"
                        onClick={() =>
                          setResume({
                            ...resume,
                            education: resume.education.filter((_, i) => i !== ei),
                          })
                        }
                      >
                        Remove
                      </button>
                    </div>
                    <div style={{ display: "grid", gridTemplateColumns: "1fr 1fr 1fr 1fr", gap: 6 }}>
                      <input
                        type="text"
                        value={edu.start_date ?? ""}
                        placeholder="Start Date (optional)"
                        onChange={(e) => {
                          const next = [...resume.education];
                          next[ei] = { ...edu, start_date: e.target.value || null };
                          setResume({ ...resume, education: next });
                        }}
                      />
                      <input
                        type="text"
                        value={edu.end_date ?? ""}
                        placeholder="Graduation (e.g. Expected Dec 2026)"
                        onChange={(e) => {
                          const next = [...resume.education];
                          next[ei] = { ...edu, end_date: e.target.value || null };
                          setResume({ ...resume, education: next });
                        }}
                      />
                      <input
                        type="text"
                        value={edu.gpa ?? ""}
                        placeholder="GPA (optional)"
                        onChange={(e) => {
                          const next = [...resume.education];
                          next[ei] = { ...edu, gpa: e.target.value || null };
                          setResume({ ...resume, education: next });
                        }}
                      />
                      <input
                        type="text"
                        value={(edu.honors_or_coursework ?? []).join(", ")}
                        placeholder="Honors / Coursework"
                        onChange={(e) => {
                          const next = [...resume.education];
                          next[ei] = {
                            ...edu,
                            honors_or_coursework: e.target.value
                              .split(",")
                              .map((s) => s.trim())
                              .filter(Boolean),
                          };
                          setResume({ ...resume, education: next });
                        }}
                      />
                    </div>
                  </div>
                ))}
              </CollapsibleSection>

              <CollapsibleSection
                title="Certifications & Licenses"
                count={resume.certifications.length}
                defaultOpen={true}
                action={
                  <button
                    type="button"
                    className="btn btn-sm"
                    onClick={() => {
                      const idx = resume.certifications.length + 1;
                      setResume({
                        ...resume,
                        certifications: [
                          ...resume.certifications,
                          {
                            id: `cert_${String(idx).padStart(2, "0")}`,
                            name: "",
                            issuer: null,
                            date: null,
                            expiry_date: null,
                            credential_id: null,
                            status: null,
                          },
                        ],
                      });
                    }}
                  >
                    + Add Certification
                  </button>
                }
              >
                {resume.certifications.map((cert, ci) => (
                  <div
                    key={cert.id || ci}
                    style={{ display: "grid", gridTemplateColumns: "auto 1.5fr 1fr 1fr 1fr 1fr auto", gap: 6, alignItems: "center" }}
                  >
                    <span className="mono badge">{cert.id}</span>
                    <input
                      type="text"
                      value={cert.name}
                      placeholder="Certification Name"
                      onChange={(e) => {
                        const next = [...resume.certifications];
                        next[ci] = { ...cert, name: e.target.value };
                        setResume({ ...resume, certifications: next });
                      }}
                    />
                    <input
                      type="text"
                      value={cert.issuer ?? ""}
                      placeholder="Issuer"
                      onChange={(e) => {
                        const next = [...resume.certifications];
                        next[ci] = { ...cert, issuer: e.target.value || null };
                        setResume({ ...resume, certifications: next });
                      }}
                    />
                    <input
                      type="text"
                      value={cert.credential_id ?? ""}
                      placeholder="Exam Code / ID"
                      onChange={(e) => {
                        const next = [...resume.certifications];
                        next[ci] = { ...cert, credential_id: e.target.value || null };
                        setResume({ ...resume, certifications: next });
                      }}
                    />
                    <input
                      type="text"
                      value={cert.date ?? ""}
                      placeholder="Date (e.g. Aug 2024)"
                      onChange={(e) => {
                        const next = [...resume.certifications];
                        next[ci] = { ...cert, date: e.target.value || null };
                        setResume({ ...resume, certifications: next });
                      }}
                    />
                    <input
                      type="text"
                      value={cert.status ?? ""}
                      placeholder="Status (Active / In Progress)"
                      onChange={(e) => {
                        const next = [...resume.certifications];
                        next[ci] = { ...cert, status: e.target.value || null };
                        setResume({ ...resume, certifications: next });
                      }}
                    />
                    <button
                      type="button"
                      className="btn btn-danger btn-sm"
                      onClick={() =>
                        setResume({
                          ...resume,
                          certifications: resume.certifications.filter((_, i) => i !== ci),
                        })
                      }
                    >
                      x
                    </button>
                  </div>
                ))}
              </CollapsibleSection>

              <CollapsibleSection
                title="Technical Skills"
                count={resume.skills.length}
                defaultOpen={true}
                action={
                  <button
                    type="button"
                    className="btn btn-sm"
                    onClick={() => {
                      const idx = resume.skills.length + 1;
                      setResume({
                        ...resume,
                        skills: [
                          ...resume.skills,
                          {
                            id: `skill_${String(idx).padStart(2, "0")}`,
                            category: "Skills",
                            items: [],
                          },
                        ],
                      });
                    }}
                  >
                    + Add Skill Category
                  </button>
                }
              >
                {resume.skills.map((cat, si) => (
                  <div
                    key={cat.id || si}
                    style={{ display: "grid", gridTemplateColumns: "auto 180px 1fr auto", gap: 6, alignItems: "center" }}
                  >
                    <span className="mono badge">{cat.id}</span>
                    <input
                      type="text"
                      value={cat.category}
                      placeholder="Category"
                      onChange={(e) => {
                        const next = [...resume.skills];
                        next[si] = { ...cat, category: e.target.value };
                        setResume({ ...resume, skills: next });
                      }}
                    />
                    <input
                      type="text"
                      value={cat.items.join(", ")}
                      placeholder="Rust, C#, SQL, Linux..."
                      onChange={(e) => {
                        const next = [...resume.skills];
                        next[si] = {
                          ...cat,
                          items: e.target.value
                            .split(",")
                            .map((s) => s.trim())
                            .filter(Boolean),
                        };
                        setResume({ ...resume, skills: next });
                      }}
                    />
                    <button
                      type="button"
                      className="btn btn-danger btn-sm"
                      onClick={() =>
                        setResume({
                          ...resume,
                          skills: resume.skills.filter((_, i) => i !== si),
                        })
                      }
                    >
                      x
                    </button>
                  </div>
                ))}
              </CollapsibleSection>

              <CollapsibleSection
                title="Additional Sections (Awards, Volunteer, Publications, Languages)"
                count={
                  (resume.awards?.length ?? 0) +
                  (resume.leadership_and_volunteer?.length ?? 0) +
                  (resume.publications?.length ?? 0) +
                  (resume.languages?.length ?? 0)
                }
                defaultOpen={false}
              >
                <div style={{ display: "flex", gap: 8, flexWrap: "wrap" }}>
                  <button
                    type="button"
                    className="btn btn-sm"
                    onClick={() =>
                      setResume({
                        ...resume,
                        awards: [
                          ...(resume.awards ?? []),
                          {
                            id: `award_${String((resume.awards?.length ?? 0) + 1).padStart(2, "0")}`,
                            title: "",
                            issuer: null,
                            date: null,
                            description: null,
                          },
                        ],
                      })
                    }
                  >
                    + Add Award
                  </button>
                  <button
                    type="button"
                    className="btn btn-sm"
                    onClick={() =>
                      setResume({
                        ...resume,
                        languages: [
                          ...(resume.languages ?? []),
                          {
                            id: `lang_${String((resume.languages?.length ?? 0) + 1).padStart(2, "0")}`,
                            language: "",
                            proficiency: null,
                          },
                        ],
                      })
                    }
                  >
                    + Add Language
                  </button>
                </div>
                {(resume.awards ?? []).map((a, ai) => (
                  <div key={a.id || ai} style={{ display: "grid", gridTemplateColumns: "auto 1fr 1fr 120px auto", gap: 6, alignItems: "center" }}>
                    <span className="mono badge">{a.id}</span>
                    <input
                      type="text"
                      value={a.title}
                      placeholder="Award Title"
                      onChange={(e) => {
                        const next = [...(resume.awards ?? [])];
                        next[ai] = { ...a, title: e.target.value };
                        setResume({ ...resume, awards: next });
                      }}
                    />
                    <input
                      type="text"
                      value={a.issuer ?? ""}
                      placeholder="Issuer"
                      onChange={(e) => {
                        const next = [...(resume.awards ?? [])];
                        next[ai] = { ...a, issuer: e.target.value || null };
                        setResume({ ...resume, awards: next });
                      }}
                    />
                    <input
                      type="text"
                      value={a.date ?? ""}
                      placeholder="Date"
                      onChange={(e) => {
                        const next = [...(resume.awards ?? [])];
                        next[ai] = { ...a, date: e.target.value || null };
                        setResume({ ...resume, awards: next });
                      }}
                    />
                    <button
                      type="button"
                      className="btn btn-danger btn-sm"
                      onClick={() =>
                        setResume({
                          ...resume,
                          awards: (resume.awards ?? []).filter((_, i) => i !== ai),
                        })
                      }
                    >
                      x
                    </button>
                  </div>
                ))}
                {(resume.languages ?? []).map((l, li) => (
                  <div key={l.id || li} style={{ display: "grid", gridTemplateColumns: "auto 1fr 1fr auto", gap: 6, alignItems: "center" }}>
                    <span className="mono badge">{l.id}</span>
                    <input
                      type="text"
                      value={l.language}
                      placeholder="Language"
                      onChange={(e) => {
                        const next = [...(resume.languages ?? [])];
                        next[li] = { ...l, language: e.target.value };
                        setResume({ ...resume, languages: next });
                      }}
                    />
                    <input
                      type="text"
                      value={l.proficiency ?? ""}
                      placeholder="Proficiency (e.g. Native, Professional)"
                      onChange={(e) => {
                        const next = [...(resume.languages ?? [])];
                        next[li] = { ...l, proficiency: e.target.value || null };
                        setResume({ ...resume, languages: next });
                      }}
                    />
                    <button
                      type="button"
                      className="btn btn-danger btn-sm"
                      onClick={() =>
                        setResume({
                          ...resume,
                          languages: (resume.languages ?? []).filter((_, i) => i !== li),
                        })
                      }
                    >
                      x
                    </button>
                  </div>
                ))}
              </CollapsibleSection>
            </>
          )}

          {/* TAB 2: USER BIO & STYLE SAMPLES */}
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
                  <div
                    key={i}
                    style={{
                      fontSize: 12.5,
                      padding: "4px 0",
                      borderTop: i > 0 ? "1px solid var(--border)" : "none",
                    }}
                  >
                    {s}
                  </div>
                ))}
              </div>
            </>
          )}

          {/* TAB 3: REFERENCE MATERIALS */}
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

          {/* TAB 4: ADVANCED RAW YAML */}
          {tab === "raw_yaml" && (
            <div style={{ display: "flex", flexDirection: "column", gap: 8 }}>
              <div className="panel muted" style={{ fontSize: 12 }}>
                Advanced view for inspecting or editing raw <code>master_resume.yaml</code> directly. Prefer the Structured Vault tab for routine edits.
              </div>
              <textarea
                rows={28}
                className="mono"
                value={yamlText}
                onChange={(e) => setYamlText(e.target.value)}
              />
            </div>
          )}
        </div>

        {previewPdfUrl && (
          <div
            style={{
              borderLeft: "1px solid var(--border)",
              background: "var(--surface)",
              display: "flex",
              flexDirection: "column",
              padding: 10,
              gap: 8,
              height: "100%",
            }}
          >
            <div style={{ display: "flex", justifyContent: "space-between", alignItems: "center" }}>
              <div style={{ display: "flex", gap: 6, alignItems: "center" }}>
                <span className="label">Master Resume PDF Preview</span>
                {pdfPreview && (
                  <span className={`badge ${pdfPreview.exceeds_one_page ? "badge-amber" : "badge-green"}`}>
                    {pdfPreview.page_count}p
                  </span>
                )}
              </div>
              <button type="button" className="btn btn-sm" onClick={() => setPdfPreview(null)}>
                Close Preview
              </button>
            </div>
            <iframe title="Master Resume Preview" className="pdf-frame" src={previewPdfUrl} />
          </div>
        )}
      </div>
    </div>
  );
}
