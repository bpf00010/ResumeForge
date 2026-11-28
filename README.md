# ResumeForge

Local-first Windows desktop utility in Rust, Tauri v2, and embedded Typst for grounded resume tailoring, cover letter generation, deterministic JD match scoring, and interview history cross-referencing.

---

## Core Features

### 1. Three Grounded Workflows
* **Mode A — Auto Generate:** Evaluates a job description against your Master Resume, User Bio, and selected Reference Documents; computes Before/After Match Scores; generates a tailored 1-page Typst Resume PDF, a concise Cover Letter (Markdown + PDF), and a word-level Diff & Provenance map.
* **Mode B — Guided Q&A Generate:** Runs a Pass 1 gap analysis returning 3–6 concrete questions (`FACT / ESTIMATE / UNKNOWN`, never guessing), collects verified answers (with optional `Save to Reference Vault` persistence as `ref_*`), and runs Pass 2 grounded synthesis.
* **Mode C — Resume Review & Match Score:** Audits your Master Resume against a pasted JD or standalone, returning a 4-category Match Score breakdown, bullet diagnostics with `[ADD REAL METRIC: ...]` rewrites, separated missing requirements, and Top 5 Actionable Fixes.

### 2. 5-Layer Deterministic Anti-Hallucination Engine + Voice Linter
Every generated resume and cover letter passes deterministic Rust verification in `crates/forge-core/src/verify/` before Typst compilation:
1. **Immutable Entity Lock:** LLM outputs reference IDs (`exp_01`, `edu_01`, `cert_01`); Rust injects canonical employers, titles, dates, schools, degrees, and certifications strictly from `master_resume.yaml` and rejects override tampering.
2. **Mandatory Source Provenance:** Every bullet, summary, skill item, and cover-letter paragraph must cite valid `source_ids` from the Vault, User Bio, selected Reference Docs, or Q&A session.
3. **Numeric & Metric Integrity Gate:** Regex-extracts numbers, percentages, currency values, multipliers, and dates, normalizing formatting and requiring verbatim presence in the cited `source_ids`.
4. **Verified Skill Allowlist Gate:** Every output skill must case-insensitively match verified Vault/Bio/Ref/Q&A text; unverified JD keywords are stripped and routed to `missing_requirements`.
5. **Voice/Anti-Jargon Linter & Targeted Auto-Repair:** Flags corporate/AI clichés (with an allowlist exception if present in the author's own Vault/Bio), enforces <= 3 cover-letter paragraphs, tracks bullet rewrite-ratio drift, and runs at most one targeted repair pass before requiring manual override for unresolved errors.

### 3. 4 LLM Backends with Parallel Auto-Detect
* **Open WebUI** (probes saved URL and ports `12000`, `8080`, `3000`; supports `/api/chat/completions` and `/openai/chat/completions`)
* **Ollama (Direct)** (`http://127.0.0.1:11434/v1/chat/completions`, no API key required)
* **Antigravity (`agy`)** (headless CLI subprocess wrapper with configurable binary override)
* **OpenRouter** (`https://openrouter.ai/api/v1/chat/completions`, schema support + `response-healing`)
* Fast/Primary model split supported across all providers, with live searchable model comboboxes and one-click connection/inference testing.

### 4. In-Process Typst PDF Compilation
* Compiles ATS-friendly classic templates directly inside Rust via `typst`, `typst-pdf`, `typst-layout`, and bundled `typst-assets` fonts (`Libertinus Serif`)—no Python, no LaTeX, and no external `typst.exe` required.
* Automatic 1-page check (verified with `PagedDocument` and `lopdf`) with configurable compact trim pass.

### 5. Application History & Portable Vault Backup
* Persists every run to SQLite (`rusqlite` with numbered migrations) and mirrors clean artifacts into `~/ResumeForge/history/YYYY-MM-DD_<Company>_<Role>/` (`Resume_*.pdf`, `resume.yaml`, `CoverLetter_*.pdf`, `cover_letter.md`, `job_description.txt`, `audit_metadata.json`).
* Fast split-pane **History** view with search/filter/sort and a **4-Tab Interview Prep Inspector** (Submitted Resume, Cover Letter, Original JD & Match Score, Diff/Provenance/Q&A & autosaved Interview Notes).
* Secret-free `.zip` backup and restore (`rusqlite::backup` + Vault files).

---

## Screenshots

| Workspace Workbench | Settings & Auto-Detect | History & Interview Inspector |
| --- | --- | --- |
| ![Workspace](docs/screenshots/workspace.png) | ![Settings](docs/screenshots/settings.png) | ![History](docs/screenshots/history.png) |

---

## Installation (Windows)

Download the latest release from [GitHub Releases](https://github.com/bpf00010/ResumeForge/releases/latest):
* `ResumeForge-1.0.0-windows-x64-setup.exe` — Standard Windows NSIS installer.
* `ResumeForge-1.0.0-windows-x64-portable.exe` — Standalone portable executable.

Verify downloads against `SHA256SUMS.txt` using PowerShell:
```powershell
Get-FileHash .\ResumeForge-1.0.0-windows-x64-portable.exe -Algorithm SHA256
```

Requires Windows 10/11 (x64) with Microsoft Edge WebView2 Runtime (pre-installed on Windows 11).

---

## Build from Source

### Prerequisites
* **Rust** (1.85+ / Edition 2024)
* **Node.js** (20+) & **npm**
* **Windows 10/11** with WebView2 Runtime and MSVC build tools

### Commands
```powershell
git clone https://github.com/bpf00010/ResumeForge.git
cd ResumeForge
npm install

# Run TypeScript check and Rust test suite
npx tsc --noEmit
cargo test --workspace

# Run in development mode
npm run tauri dev

# Build standalone portable EXE + NSIS installer + SHA256SUMS.txt into dist-release/
.\scripts\build-release.ps1
```

---

## Architecture

* `crates/forge-core`: Pure UI-agnostic Rust domain library (Vault YAML/MD/PDF/DOCX import, SQLite + migrations, LLM providers + auto-detect, 5-layer verification + voice linter, deterministic `MatchScore`, in-process Typst PDF compiler, `.zip` backup/restore).
* `src-tauri`: Thin Tauri v2 IPC command bridge + structured `AppError` serializer.
* `ui/`: Utility-first React + TypeScript frontend (`Segoe UI` + `Cascadia Code`/`Consolas`, dark/light neutral palette, WebView2 `Blob` PDF previews).

---

## Privacy & Security

* **Local-first storage:** Vault files and SQLite database stay on your machine under `%APPDATA%\ResumeForge\` and `~/ResumeForge/history/` (unless overridden in Settings).
* **OS Credential Manager:** OpenRouter and Open WebUI API keys are stored in Windows Credential Manager via `keyring`, never written to SQLite, plaintext config files, or `.zip` vault backups.
* **Zero telemetry:** No analytics, crash reporting, or background network calls outside explicit provider model queries and completions.

---

## License

MIT — see [LICENSE](LICENSE).
