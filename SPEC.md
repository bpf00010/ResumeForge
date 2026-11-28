# ResumeForge — Technical Specification

**ResumeForge** is a local-first Windows desktop utility written in Rust (with a thin Tauri v2 bridge and a minimal, utility-first React + TypeScript UI) for grounded job application workflows: resume tailoring, cover letter generation, resume review with deterministic match scoring, and interview history cross-referencing.

---

## 1. Workspace Architecture

```text
ResumeForge/
├── SPEC.md
├── Cargo.toml                  # Workspace root
├── crates/
│   └── forge-core/             # 100% UI-agnostic domain engine
│       ├── Cargo.toml
│       ├── migrations/         # Numbered SQLite migrations (0001_initial_schema.sql, ...)
│       ├── assets/templates/   # Bundled ATS-friendly .typ templates (classic resume + cover letter)
│       └── src/
│           ├── lib.rs
│           ├── error.rs        # Typed ForgeError enum
│           ├── secrets.rs      # OS Credential Manager (keyring) abstraction
│           ├── scoring.rs      # Deterministic MatchScore rubric (0-100)
│           ├── vault/          # MasterResume YAML, UserBio MD, ReferenceDocs, PDF/DOCX import
│           ├── db/             # SQLite connection, migrations, repository queries
│           ├── llm/            # LlmProvider trait + OpenRouter, OpenWebUI, Antigravity (agy CLI)
│           ├── verify/         # 5-Layer Zero-Hallucination Engine + Voice/Anti-Jargon Linter + Diff
│           ├── render/         # In-process Typst compiler + bundled fonts + 1-page gate
│           └── pipeline/       # Mode A, Mode B (2-pass Q&A), Mode C, History export
├── src-tauri/                  # Thin Tauri v2 IPC bridge + AppError serializer (Milestone 2)
└── ui/                         # Utility-first React + TypeScript frontend (Milestone 2)
```

### Architectural Boundaries
* **All domain logic lives in `forge-core`**. `src-tauri` contains only thin async command wrappers, Tauri state wiring, OS file-dialog/shell openers, and `AppError` serialization (`{ kind, message }`). TypeScript contains zero business logic.
* **No Python, no LaTeX, no external `typst.exe`**. PDF compilation runs statically in-process via `typst` + `typst-pdf` + `typst-layout` + `typst-assets` (bundled fonts).
* **Secrets never touch SQLite or plaintext config files**. OpenRouter and Open WebUI API tokens are stored in Windows Credential Manager via `keyring` (`service = "ResumeForge"`).

---

## 2. Persistent Local Vault & Storage

Mirrored plain files in `%APPDATA%\ResumeForge\vault\` (or configurable `AppPaths` for tests) paired with SQLite (`%APPDATA%\ResumeForge\resumeforge.db`):

1. **`master_resume.yaml`**: Holds all verified roles, projects, education, certifications, and skills. Every entity and bullet carries an immutable ID (`exp_01`, `exp_01_b2`, `proj_02_b1`, `edu_01`, `cert_01`, `skill_08`). Includes a one-time import helper parsing plain text, `.docx`, or `.pdf` into a draft YAML for review.
2. **`user_bio.md`**: Background context, target roles, career focus, and **Writing Style Samples** (2–4 authentic plain-spoken prose/bullet samples used as the voice anchor).
3. **`refs/` (`ref_01`, `ref_02`, ...)**: Local library of Markdown, TXT, or extracted PDF reference documents (cert notes, architecture write-ups, homelab breakdowns, quantified wins), selectable via checkboxes per run.

### SQLite Schema (`0001_initial_schema.sql`)
Managed via `rusqlite` + `rusqlite_migration` (`PRAGMA user_version`):
* `settings`: Non-secret app preferences (active provider, primary/fast models, Open WebUI base URL & endpoint mode, `agy` binary override, theme, custom vault/history paths).
* `reference_docs`: Metadata, ID (`ref_XX`), title, path, source type, word count, created/updated timestamps.
* `applications`: Saved application runs (`id`, `company`, `role`, `job_url`, `status`, `jd_text`, `mode`, `provider`, `model_primary`, `model_fast`, `before_score_json`, `after_score_json`, `tailored_resume_json`, `cover_letter_md`, `verification_json`, `review_json`, `folder_path`, `created_at`, `updated_at`).
* `qa_sessions`: Mode B Q&A questions, `FACT/ESTIMATE/UNKNOWN` classification, user answers, skip flags, and `saved_ref_id`.

### Application History Folder (`~/ResumeForge/history/YYYY-MM-DD_<Company>_<Role>/`)
Each saved run writes:
* `Resume_<Company>_<Role>.pdf`
* `Cover_Letter_<Company>_<Role>.pdf` & `cover_letter.md`
* `job_description.txt`
* `metadata.json` (match scores, provenance map, Q&A transcript, verification report)

---

## 3. Deterministic Match Score Rubric (0–100)

`MatchScore`:
* `hard_skills` (`0..=40`): Explicit coverage of required technical stack, tools, and certifications.
* `experience_relevance` (`0..=30`): Alignment of roles, projects, and responsibilities with JD duties.
* `impact_specificity` (`0..=15`): Verified metrics, scope, and concrete technical outcomes.
* `preferred_domain` (`0..=15`): Nice-to-have tools, environment fit, and terminology overlap.
* Invariant enforced in Rust: `total == hard_skills + experience_relevance + impact_specificity + preferred_domain`.
* Companion fields: `matched_requirements`, `partial_matches`, `missing_requirements`, `verdict` (2–3 concise sentences).

---

## 4. Three Application Modes

* **Mode A — Auto Generate**: Computes Before/After `MatchScore`, selects & minimally adapts verified bullets/skills, compiles 1-page Resume PDF + Cover Letter (MD + PDF), outputs word-level diff, provenance map, and matched vs. missing keywords.
* **Mode B — Guided Q&A Generate**:
  * *Pass 1 (Gap Analysis)*: Returns 3–6 concrete, non-fluffy questions targeting unrecorded metrics, scale, or adjacent tools (`FACT / ESTIMATE / UNKNOWN`, never guessing).
  * *Interactive Form*: Answer, `Skip`, or `Save to Reference Vault` (persists verified answers as `ref_*`).
  * *Pass 2 (Grounded Synthesis)*: Generates tailored resume, cover letter, Before/After Match Scores, and diff grounded in Vault + Q&A answers; persists transcript.
* **Mode C — Resume Review & Improvement**: Evaluates against a pasted JD or standalone. Produces Match Score / Strength Audit, bullet-by-bullet diagnostics with plain-spoken rewrites using explicit `[ADD REAL METRIC: ...]` placeholders, separated `missing_requirements`, and Top 5 Actionable Fixes (with one-click launch into Mode B Q&A).

---

## 5. 5-Layer Zero-Hallucination Engine & Voice Linter (`forge-core/src/verify/`)

Every generated resume and cover letter passes deterministic Rust verification before Typst compilation:

1. **Layer 1 — Immutable Entity Lock**: LLM returns IDs (`exp_01`, `edu_01`, `cert_02`, `proj_01`)—never authoritative employer names, titles, dates, schools, degrees, or certification names. Rust injects canonical values from `master_resume.yaml` and flags any entity-tampering attempt.
2. **Layer 2 — Mandatory Source Provenance (`source_ids`)**: Every tailored bullet, skill item, and cover-letter factual claim must carry a non-empty `source_ids: Vec<String>` resolving strictly to known Vault / Bio / selected Ref / Q&A IDs.
3. **Layer 3 — Numeric & Metric Integrity Gate**: Regex-extracts numbers, percentages, currency, multipliers, counts, and years from every generated bullet and cover-letter claim, normalizes them, and verifies each appears verbatim in the combined text of its cited `source_ids`.
4. **Layer 4 — Verified Skill Allowlist Gate**: Every skill in the output Skills section must case-insensitively match a skill/tool explicitly present in the Master Resume, User Bio, selected Reference Docs, or Q&A answers. Unverified JD keywords are rejected and routed to `missing_requirements`.
5. **Layer 5 — Voice Linter & Auto-Repair Loop**:
   * Deterministic cliché/AI-slop blocklist (`spearheaded`, `synergized`, `leveraged`, `cutting-edge`, `robust`, `seamless`, `holistic`, `dynamic`, `passionate about`, `proven track record`, `delve`, `elevate`, `game-changing`, `fostered`, `testament to`, `in today's fast-paced`) with **allowlist exception** if literally present in `master_resume.yaml` or `user_bio.md`.
   * Cover letter constraints: max 3 paragraphs, no generic openings, em-dash limit.
   * **Rewrite-ratio warning**: Flags edited bullets with excessive word-level divergence from their source bullet.
   * On any violation, executes **at most ONE targeted auto-repair LLM call** citing the exact failing lines/rules; unresolved issues remain flagged in red and require explicit manual override before PDF export.

---

## 6. LLM Provider Layer (3 Backends)

Async `LlmProvider` trait (`list_models`, `complete_json<T>`, `complete_text`) with fast/primary model split:
1. **OpenRouter (`openrouter`)**: `https://openrouter.ai/api/v1/chat/completions` + `GET /models`, Bearer token from `keyring`, JSON schema + `response-healing`.
2. **Open WebUI (`openwebui`)**: Configurable base URL (default `http://127.0.0.1:12000`), toggle between `/api/chat/completions` and `/openai/chat/completions`, `GET /api/models`, Bearer token from `keyring`.
3. **Antigravity (`antigravity`)**: Async `tokio::process::Command` invoking `agy -p ... --output-format json|stream-json --model <model> --disable-slash-commands`, configurable binary path, clear diagnostics if `agy` is missing or unauthenticated.

---

## 7. In-Process Typst PDF Rendering

* Bundled classic single-column ATS-friendly `.typ` template modeled after `rendercv` classic / `ferrocv` classic, using bundled `typst-assets` fonts (`Libertinus Serif`, `DejaVu Sans Mono`).
* `PagedDocument::pages().len()` (cross-checked with `lopdf` when needed) enforces the 1-page resume check; returns `exceeds_one_page: true` and triggers an optional concise trim pass if `page_count > 1`.

---

## 8. UI Mandate (Milestones 2 & 3)

* Flat utility desktop chrome (Yaak / Linear / VS Code aesthetic), fixed narrow left sidebar (`Workspace`, `Vault`, `History`, `Settings`), 1px hairline borders, crisp split-pane workbench.
* Neutral gray dark (`#111214` / `#18191C`) & light (`#FAFAFA` / `#FFFFFF`) themes, single muted slate-blue accent (`#3B6EA5`), semantic red/amber/green strictly for validation/diffs/scores.
* Native `Segoe UI` + `Cascadia Code`/`Consolas` monospace. Zero gradients, glassmorphism, sparkles, or marketing copy.

---

## 9. Milestones

1. **Milestone 1 (`forge-core` Engine & Adversarial Tests)**: Workspace + `SPEC.md`, SQLite migrations, Vault YAML/MD/Refs + import helper, 3 LLM providers (mocked tests), 5-Layer Zero-Hallucination Engine + Voice Linter + adversarial `cargo test` suite, MatchScore checks, in-process Typst PDF rendering + 1-page check.
2. **Milestone 2 (Tauri v2 Bridge & Anti-Slop UI)**: `src-tauri` IPC commands + `AppError`, minimal React + TS workbench (`Vault`, `Settings` + provider tests, `Workspace` Modes A/B/C), live PDF preview, interactive Diff & Provenance Inspector.
3. **Milestone 3 (History Vault & Packaging)**: Searchable `History` view + 4-Tab Interview Inspector, status updates, first-run sample vault generator, `cargo tauri build` verification.
