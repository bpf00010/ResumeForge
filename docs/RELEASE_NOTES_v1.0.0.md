# ResumeForge v1.0.0

Initial public release of **ResumeForge**, a local-first Windows desktop utility written in Rust, Tauri v2, and embedded Typst for grounded resume tailoring, cover letter generation, JD match scoring, and interview history cross-referencing.

## Highlights

* **Zero-Hallucination Grounding (5-Layer Rust Verification):**
  * **Immutable Entity Lock:** Employer names, job titles, dates, schools, degrees, and certifications are injected strictly from `master_resume.yaml` by ID.
  * **Mandatory `source_ids` Provenance & Numeric Integrity:** Every claim must cite valid Vault/Bio/Ref/Q&A IDs, and all metrics/numbers/dates are verified verbatim against cited sources.
  * **Verified Skill Allowlist & Voice Linter:** Unverified JD skills are routed to `missing_requirements`; corporate/AI clichés are flagged (unless present in your own Vault/Bio) with a single targeted auto-repair pass.
* **Three Grounded Workflows:** Auto Generate (Mode A), Guided Q&A with `FACT/ESTIMATE/UNKNOWN` gap interviewing and Save-to-Vault (Mode B), and Resume Review + Match Score (Mode C).
* **4 LLM Backends + Auto-Detect:** Supports local Open WebUI, direct Ollama (`127.0.0.1:11434`), Antigravity (`agy` CLI), and OpenRouter. API tokens are stored exclusively in Windows Credential Manager via `keyring`.
* **In-Process Typst PDF Rendering:** Zero LaTeX or Python dependencies; bundled ATS-friendly classic template with automatic 1-page check.
* **Application History & Interview Prep Inspector:** Collision-safe artifact folders, SQLite search/filter/sort, 4-tab inspector with clickable bullet provenance and autosaved interview notes, plus secret-free `.zip` Vault backup/restore.

## Artifacts & SHA256 Verification

* `ResumeForge-1.0.0-windows-x64-setup.exe` — Windows x64 NSIS installer
* `ResumeForge-1.0.0-windows-x64-portable.exe` — Standalone Windows x64 portable executable
* `SHA256SUMS.txt` — SHA-256 checksums for release verification

Verify checksums in PowerShell:
```powershell
Get-FileHash .\ResumeForge-1.0.0-windows-x64-portable.exe -Algorithm SHA256
Get-FileHash .\ResumeForge-1.0.0-windows-x64-setup.exe -Algorithm SHA256
Get-Content .\SHA256SUMS.txt
```

## System Requirements

* Windows 10 or Windows 11 (x64)
* Microsoft Edge WebView2 Runtime (pre-installed on Windows 11)
