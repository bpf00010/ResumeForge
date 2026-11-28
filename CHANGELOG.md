# Changelog

All notable changes to this project will be documented in this file.

The format is based on [Keep a Changelog](https://keepachangelog.com/en/1.1.0/),
and this project adheres to [Semantic Versioning](https://semver.org/spec/v2.0.0.html).

## [1.0.0] - 2026-11-28

### Added
* **Core Engine (`forge-core`):**
  * Persistent local Vault (`master_resume.yaml`, `user_bio.md`, and `ref_*` Reference Materials) with immutable entity/bullet IDs and `.pdf`/`.docx`/`.txt`/`.md` draft resume import.
  * SQLite persistence (`rusqlite` with numbered migrations `0001`–`0002`) for reference docs, application runs, Mode B Q&A sessions, settings, and interview notes.
  * **5-Layer Zero-Hallucination Engine + Voice Linter:** Immutable Entity Lock, mandatory `source_ids` provenance, regex-normalized numeric/metric integrity gate, verified skill allowlist gate, corporate/AI cliché linter with author-Vault allowlist exception, rewrite-ratio drift warnings, and single-pass targeted auto-repair loop.
  * Deterministic `MatchScore` rubric (`hard_skills` 0–40, `experience_relevance` 0–30, `impact_specificity` 0–15, `preferred_domain` 0–15) enforcing exact component summation.
  * In-process Typst 0.15 PDF compiler with bundled ATS-friendly classic templates, embedded `typst-assets` fonts, and 1-page check/compact trim pass.
  * 4 LLM providers (`openwebui`, `ollama`, `antigravity`, `openrouter`) with parallel local environment auto-detect (`detect_providers`) and Windows Credential Manager secret storage via `keyring`.
  * Secret-free `.zip` Vault + SQLite backup/restore using `rusqlite::backup`.
* **Desktop Application (`src-tauri` + `ui`):**
  * Thin Tauri v2 IPC bridge with structured `AppError` serialization.
  * Flat utility-first React + TypeScript workbench (Dark & Light themes) with `Workspace` (Modes A/B/C, live searchable model comboboxes, PDF `Blob` previews, Diff & Provenance Inspector), `Vault`, `History` (search/filter/sort + 4-Tab Interview Prep Inspector), and 4-tab `Settings` suite.
  * Global keyboard shortcuts (`Ctrl+1..4`, `Ctrl+Enter`, `Ctrl+S`, `Ctrl+F`) and inline first-run onboarding.
