import { invoke } from "@tauri-apps/api/core";
import { listen, UnlistenFn } from "@tauri-apps/api/event";
import type {
  AppError,
  ApplicationDetail,
  ApplicationFilter,
  ApplicationRecord,
  ApplicationStatus,
  AppSettings,
  BackupSummary,
  DraftImportResult,
  EnvironmentScanResult,
  FullSettingsState,
  LiveTestResult,
  MasterResume,
  ModelInfo,
  PdfRenderOptions,
  ProviderId,
  QaGapAnalysisResult,
  QaUserAnswer,
  ReferenceDoc,
  ResumeReviewResult,
  SamplePdfPreviewResult,
  UserBio,
  VaultClarificationAnswer,
  VaultExtractionDraft,
  VaultSnapshot,
  VerifiedCoverLetter,
  VerifiedResume,
  WorkspaceRunResult,
} from "./types";

export function formatAppError(err: unknown): string {
  if (typeof err === "object" && err !== null && "kind" in err && "message" in err) {
    const typed = err as AppError;
    return `[${typed.kind}] ${typed.message}`;
  }
  if (err instanceof Error) return err.message;
  return String(err);
}

export function base64ToPdfBlobUrl(b64: string): string {
  const binary = atob(b64);
  const bytes = new Uint8Array(binary.length);
  for (let i = 0; i < binary.length; i++) {
    bytes[i] = binary.charCodeAt(i);
  }
  const blob = new Blob([bytes], { type: "application/pdf" });
  return URL.createObjectURL(blob);
}

export async function listenProgress(
  handler: (payload: { stage: string; detail: string }) => void,
): Promise<UnlistenFn> {
  return listen<{ stage: string; detail: string }>("forge://progress", (event) => {
    handler(event.payload);
  });
}

// Vault commands
export const vaultGetState = () => invoke<VaultSnapshot>("vault_get_state");
export const vaultLoadSampleEngineeringVault = () =>
  invoke<VaultSnapshot>("vault_load_sample_engineering_vault");
export const vaultSaveMasterResume = (resume: MasterResume) =>
  invoke<VaultSnapshot>("vault_save_master_resume", { resume });
export const vaultSaveMasterResumeYaml = (yaml: string) =>
  invoke<VaultSnapshot>("vault_save_master_resume_yaml", { yaml });
export const vaultSaveUserBio = (markdown: string) =>
  invoke<UserBio>("vault_save_user_bio", { markdown });
export const vaultUpsertReferenceDoc = (input: {
  id?: string | null;
  title: string;
  filename?: string | null;
  source_type?: string | null;
  content: string;
  tags?: string[];
}) => invoke<ReferenceDoc>("vault_upsert_reference_doc", { input });
export const vaultDeleteReferenceDoc = (id: string) =>
  invoke<void>("vault_delete_reference_doc", { id });
export const vaultImportReferenceFile = (filePath: string, title?: string | null) =>
  invoke<ReferenceDoc>("vault_import_reference_file", { filePath, title: title ?? null });
export const vaultImportMasterResumeDraft = (textOrPath: string, isFilePath: boolean) =>
  invoke<DraftImportResult>("vault_import_master_resume_draft", { textOrPath, isFilePath });
export const vaultAiExtract = (input: {
  provider: ProviderId;
  model: string;
  text_or_path: string;
  is_file_path: boolean;
  extra_notes?: string | null;
  merge_with_existing: boolean;
}) => invoke<VaultExtractionDraft>("vault_ai_extract", { input });
export const vaultAiFinalize = (input: {
  provider: ProviderId;
  model: string;
  draft_resume: MasterResume;
  draft_bio_markdown: string;
  answers: VaultClarificationAnswer[];
}) => invoke<VaultSnapshot>("vault_ai_finalize", { input });
export const vaultPreviewMasterPdf = (resume?: MasterResume | null) =>
  invoke<SamplePdfPreviewResult>("vault_preview_master_pdf", { resume: resume ?? null });
export const exportVaultBackup = (destZipPath: string) =>
  invoke<BackupSummary>("export_vault_backup_cmd", { destZipPath });
export const importVaultBackup = (srcZipPath: string) =>
  invoke<BackupSummary>("import_vault_backup_cmd", { srcZipPath });

// Settings & Auto-Detect commands
export const settingsGetFull = () => invoke<FullSettingsState>("settings_get_full");
export const settingsSaveFull = (settings: AppSettings) =>
  invoke<FullSettingsState>("settings_save_full", { settings });
export const settingsSaveSecret = (provider: ProviderId, apiKey: string) =>
  invoke<FullSettingsState>("settings_save_secret", { provider, apiKey });
export const settingsClearSecret = (provider: ProviderId) =>
  invoke<FullSettingsState>("settings_clear_secret", { provider });

export const detectProviders = () => invoke<EnvironmentScanResult>("detect_providers");

export const providerListModels = (provider: ProviderId, overrideEndpoint?: string | null) =>
  invoke<ModelInfo[]>("provider_list_models", {
    provider,
    overrideEndpoint: overrideEndpoint ?? null,
  });

export const providerTestLive = (
  provider: ProviderId,
  model: string,
  overrideEndpoint?: string | null,
) =>
  invoke<LiveTestResult>("provider_test_live", {
    provider,
    model,
    overrideEndpoint: overrideEndpoint ?? null,
  });

export const pdfCompileSamplePreview = (options: PdfRenderOptions) =>
  invoke<SamplePdfPreviewResult>("pdf_compile_sample_preview", { options });

// Workspace execution commands
export const workspaceRunAuto = (input: {
  company: string;
  role: string;
  job_url?: string | null;
  jd_text: string;
  selected_ref_ids: string[];
  provider: ProviderId;
  primary_model: string;
  fast_model?: string | null;
  manual_override: boolean;
}) => invoke<WorkspaceRunResult>("workspace_run_auto", { input });

export const workspaceRunQaPass1 = (input: {
  company: string;
  role: string;
  jd_text: string;
  selected_ref_ids: string[];
  provider: ProviderId;
  primary_model: string;
  fast_model?: string | null;
}) => invoke<QaGapAnalysisResult>("workspace_run_qa_pass1", { input });

export const workspaceRunQaPass2 = (input: {
  company: string;
  role: string;
  job_url?: string | null;
  jd_text: string;
  selected_ref_ids: string[];
  provider: ProviderId;
  primary_model: string;
  fast_model?: string | null;
  answers: QaUserAnswer[];
  manual_override: boolean;
}) => invoke<WorkspaceRunResult>("workspace_run_qa_pass2", { input });

export const workspaceRunReview = (input: {
  company?: string | null;
  role?: string | null;
  jd_text?: string | null;
  selected_ref_ids: string[];
  provider: ProviderId;
  primary_model: string;
  fast_model?: string | null;
}) => invoke<ResumeReviewResult>("workspace_run_review", { input });

export const workspaceExportPdfsOverride = (
  resume: VerifiedResume,
  coverLetter: VerifiedCoverLetter,
  manualOverride: boolean,
) =>
  invoke<{
    resume_pdf_base64: string;
    resume_page_count: number;
    resume_exceeds_one_page: boolean;
    cover_letter_pdf_base64: string;
    cover_letter_page_count: number;
  }>("workspace_export_pdfs_override", {
    resume,
    coverLetter,
    manualOverride,
  });

// History commands
export const searchApplications = (filter: ApplicationFilter) =>
  invoke<ApplicationRecord[]>("search_applications", { filter });
export const getApplicationDetail = (id: string) =>
  invoke<ApplicationDetail>("get_application_detail", { id });
export const updateApplicationStatus = (id: string, status: ApplicationStatus) =>
  invoke<void>("update_application_status", { id, status });
export const updateApplicationNotes = (id: string, notes: string) =>
  invoke<void>("update_application_notes", { id, notes });
export const deleteApplication = (id: string, deleteFilesOnDisk: boolean) =>
  invoke<void>("delete_application", { id, deleteFilesOnDisk });

// System commands
export const openOutputFolder = (path: string) => invoke<void>("open_output_folder", { path });
export const openFolder = (path: string) => invoke<void>("open_folder", { path });
export const openFileInSystem = (path: string) => invoke<void>("open_file_in_system", { path });
export const copyToClipboard = (text: string) => invoke<void>("copy_to_clipboard", { text });
export const getLastLlmErrorLog = () => invoke<string | null>("get_last_llm_error_log");
export const openLastLlmErrorLog = () => invoke<void>("open_last_llm_error_log");
