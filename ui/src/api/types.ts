export interface AppError {
  kind: string;
  message: string;
}

export type ProviderId = "openwebui" | "ollama" | "antigravity" | "openrouter";

export interface Basics {
  name: string;
  first_name?: string | null;
  middle_name?: string | null;
  last_name?: string | null;
  headline: string | null;
  email: string | null;
  phone: string | null;
  location: string | null;
  linkedin: string | null;
  github: string | null;
  website: string | null;
  work_authorization?: string | null;
  clearance?: string | null;
  summary: string | null;
}

export interface BulletItem {
  id: string;
  text: string;
  tags: string[];
}

export interface ExperienceEntry {
  id: string;
  company: string;
  title: string;
  location: string | null;
  employment_type?: string | null;
  start_date: string;
  end_date: string | null;
  is_current?: boolean;
  bullets: BulletItem[];
}

export interface ProjectEntry {
  id: string;
  name: string;
  subtitle_or_role?: string | null;
  url: string | null;
  technologies: string[];
  start_date?: string | null;
  end_date?: string | null;
  bullets: BulletItem[];
}

export interface EducationEntry {
  id: string;
  institution: string;
  degree: string;
  field: string | null;
  location: string | null;
  start_date: string | null;
  end_date: string | null;
  gpa: string | null;
  honors_or_coursework?: string[];
}

export interface CertificationEntry {
  id: string;
  name: string;
  issuer: string | null;
  date: string | null;
  expiry_date?: string | null;
  credential_id: string | null;
  status?: string | null;
}

export interface SkillCategory {
  id: string;
  category: string;
  items: string[];
}

export interface AwardEntry {
  id: string;
  title: string;
  issuer: string | null;
  date: string | null;
  description: string | null;
}

export interface VolunteerEntry {
  id: string;
  organization: string;
  role: string;
  location: string | null;
  start_date: string | null;
  end_date: string | null;
  bullets: BulletItem[];
}

export interface PublicationEntry {
  id: string;
  title: string;
  venue: string | null;
  date: string | null;
  url: string | null;
  authors: string | null;
}

export interface LanguageEntry {
  id: string;
  language: string;
  proficiency: string | null;
}

export interface MasterResume {
  basics: Basics;
  experience: ExperienceEntry[];
  projects: ProjectEntry[];
  education: EducationEntry[];
  certifications: CertificationEntry[];
  skills: SkillCategory[];
  awards?: AwardEntry[];
  leadership_and_volunteer?: VolunteerEntry[];
  publications?: PublicationEntry[];
  languages?: LanguageEntry[];
}

export interface VaultClarificationQuestion {
  id: string;
  field_path: string;
  question: string;
  context: string | null;
}

export interface VaultClarificationAnswer {
  id: string;
  question: string;
  answer: string;
  skipped: boolean;
}

export interface VaultExtractionDraft {
  master_resume: MasterResume;
  user_bio_markdown: string;
  clarification_questions: VaultClarificationQuestion[];
}

export interface UserBio {
  raw_markdown: string;
  style_samples: string[];
}

export interface ReferenceDoc {
  id: string;
  title: string;
  filename: string;
  source_type: string;
  content: string;
  word_count: number;
  tags: string[];
  created_at: string;
  updated_at: string;
}

export interface VaultSnapshot {
  is_empty: boolean;
  master_resume: MasterResume;
  master_resume_yaml: string;
  placeholder_warnings?: string[];
  user_bio: UserBio;
  reference_docs: ReferenceDoc[];
  vault_dir: string;
  history_dir: string;
}

export interface BackupSummary {
  archive_path: string;
  exported_at: string;
  reference_doc_count: number;
  included_files: string[];
}

export type ApplicationStatus =
  | "Draft"
  | "Applied"
  | "Interviewing"
  | "Offer"
  | "Rejected"
  | "Archived";

export type ApplicationSort = "newest" | "highest_score" | "company_az";

export interface ApplicationFilter {
  query?: string | null;
  status?: ApplicationStatus | null;
  mode?: string | null;
  min_score?: number | null;
  date_from?: string | null;
  date_to?: string | null;
  sort?: ApplicationSort;
}

export interface ApplicationRecord {
  id: string;
  company: string;
  role: string;
  job_url: string | null;
  status: ApplicationStatus;
  mode: string;
  provider: string;
  model_primary: string;
  model_fast: string | null;
  jd_text: string;
  selected_ref_ids: string[];
  before_score: MatchScore | null;
  after_score: MatchScore | null;
  tailored_resume_json: string | null;
  cover_letter_md: string | null;
  verification_json: string | null;
  review_json: string | null;
  diff_json: string | null;
  folder_path: string | null;
  interview_notes: string;
  created_at: string;
  updated_at: string;
}

export interface QaSessionRecord {
  id: string;
  application_id: string | null;
  question_id: string;
  question_text: string;
  classification: string;
  target_gap: string;
  answer_text: string | null;
  skipped: boolean;
  saved_ref_id: string | null;
  created_at: string;
}

export interface ApplicationDetail {
  record: ApplicationRecord;
  qa_sessions: QaSessionRecord[];
  verification: VerificationReport | null;
  bullet_diffs: BulletDiff[];
  review: ResumeReviewResult | null;
  resume: VerifiedResume | null;
  source_texts: Record<string, string>;
  resume_pdf_base64: string | null;
  resume_pdf_path: string | null;
  resume_page_count: number | null;
  cover_letter_pdf_base64: string | null;
  cover_letter_pdf_path: string | null;
}

export interface DraftImportResult {
  draft: MasterResume;
  yaml: string;
}

export interface ProviderProfile {
  primary_model: string;
  fast_model: string;
  base_url: string | null;
  endpoint_mode: "api_chat_completions" | "openai_chat_completions";
  binary_path: string | null;
}

export interface GuardrailSettings {
  default_mode: "auto" | "qa" | "review";
  timeout_secs: number;
  temperature_scoring: number;
  temperature_writing: number;
  max_repair_retries: number;
  strict_enforcement: boolean;
  rewrite_ratio_warning_threshold: number;
  cliche_blocklist: string[];
}

export interface PdfRenderOptions {
  margin_x_in: number;
  margin_y_in: number;
  font_size_pt: number;
  section_spacing_pt: number;
  one_page_policy: "warn" | "auto_trim";
  folder_template: string;
}

export interface StorageSettings {
  theme: "dark" | "light";
  custom_vault_dir: string | null;
  custom_history_dir: string | null;
}

export interface AppSettings {
  active_provider: ProviderId;
  providers: Record<string, ProviderProfile>;
  guardrails: GuardrailSettings;
  pdf: PdfRenderOptions;
  storage: StorageSettings;
}

export interface StorageDiagnostics {
  app_version: string;
  db_path: string;
  schema_version: number;
  vault_dir: string;
  history_dir: string;
  keyring_service: string;
}

export interface FullSettingsState {
  settings: AppSettings;
  has_openrouter_key: boolean;
  has_openwebui_key: boolean;
  default_cliche_blocklist: string[];
  diagnostics: StorageDiagnostics;
}

export interface ModelInfo {
  id: string;
  name: string;
  context_length?: number | null;
}

export type ProviderHealthStatus = "online" | "auth_required" | "not_configured" | "offline";

export interface DetectedProviderInfo {
  provider: ProviderId;
  status: ProviderHealthStatus;
  status_label: string;
  detected_endpoint: string | null;
  version: string | null;
  models: ModelInfo[];
  detail: string;
}

export interface EnvironmentScanResult {
  scanned_at: string;
  providers: DetectedProviderInfo[];
  recommended_provider: ProviderId | null;
}

export interface LiveTestResult {
  ok: boolean;
  provider: string;
  model: string;
  latency_ms: number;
  message: string;
  output_preview: string | null;
}

export interface SamplePdfPreviewResult {
  pdf_base64: string;
  page_count: number;
  exceeds_one_page: boolean;
  compact_applied: boolean;
  warnings: string[];
}

export interface MatchScore {
  hard_skills: number;
  experience_relevance: number;
  impact_specificity: number;
  preferred_domain: number;
  total: number;
  matched_requirements: string[];
  partial_matches: string[];
  missing_requirements: string[];
  verdict: string;
}

export interface DiffSegment {
  kind: "Equal" | "Removed" | "Added";
  text: string;
}

export interface BulletDiff {
  location: string;
  primary_source_id: string | null;
  source_ids: string[];
  source_text: string;
  tailored_text: string;
  rewrite_ratio: number;
  rewrite_warning: boolean;
  segments: DiffSegment[];
}

export interface Violation {
  layer: "EntityLock" | "SourceProvenance" | "MetricIntegrity" | "SkillAllowlist" | "VoiceLinter";
  severity: "Error" | "Warning";
  location: string;
  message: string;
  offending_token: string | null;
}

export interface VerificationReport {
  passed: boolean;
  error_count: number;
  warning_count: number;
  violations: Violation[];
  routed_missing_skills: string[];
  bullet_diffs: BulletDiff[];
  repair_attempted: boolean;
}

export interface GroundedText {
  text: string;
  source_ids: string[];
}

export interface VerifiedResume {
  basics: Basics;
  headline: string | null;
  summary: GroundedText | null;
  experience: Array<{
    id: string;
    company: string;
    title: string;
    location: string | null;
    start_date: string;
    end_date: string | null;
    bullets: Array<{ text: string; source_ids: string[]; primary_source_id: string | null }>;
  }>;
  projects: Array<{
    id: string;
    name: string;
    url: string | null;
    technologies: string[];
    bullets: Array<{ text: string; source_ids: string[]; primary_source_id: string | null }>;
  }>;
  education: EducationEntry[];
  certifications: CertificationEntry[];
  skills: Array<{ category: string; items: string[] }>;
  compact: boolean;
}

export interface VerifiedCoverLetter {
  basics: Basics;
  company: string;
  role: string;
  date: string;
  greeting: string;
  paragraphs: GroundedText[];
  signoff: string;
}

export interface RenderedPdfInfo {
  page_count: number;
  exceeds_one_page: boolean;
  compact_applied: boolean;
  warnings: string[];
}

export interface TailoredBundleResult {
  application_id: string;
  before_score: MatchScore;
  after_score: MatchScore;
  resume: VerifiedResume;
  cover_letter: VerifiedCoverLetter;
  cover_letter_markdown: string;
  verification: VerificationReport;
  resume_pdf: RenderedPdfInfo | null;
  cover_letter_pdf: RenderedPdfInfo | null;
  folder_path: string | null;
}

export interface WorkspaceRunResult {
  bundle: TailoredBundleResult;
  resume_pdf_base64: string | null;
  cover_letter_pdf_base64: string | null;
  source_texts: Record<string, string>;
}

export interface QaQuestion {
  id: string;
  question: string;
  classification: "FACT" | "ESTIMATE" | "UNKNOWN" | string;
  target_gap: string;
}

export interface QaGapAnalysisResult {
  before_score: MatchScore;
  questions: QaQuestion[];
}

export interface QaUserAnswer {
  question_id: string;
  question_text: string;
  classification: string;
  target_gap: string;
  answer_text: string;
  skipped: boolean;
  save_to_reference_vault: boolean;
}

export interface BulletDiagnostic {
  bullet_id: string;
  original_text: string;
  issue: string;
  rewrite_options: string[];
}

export interface ActionableFix {
  title: string;
  rationale: string;
  gap_question: string;
}

export interface ResumeReviewResult {
  match_score: MatchScore | null;
  strength_summary: string;
  bullet_diagnostics: BulletDiagnostic[];
  missing_requirements: string[];
  top_5_fixes: ActionableFix[];
}
