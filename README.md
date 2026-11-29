# ResumeForge

A local Windows desktop app built with Rust, Tauri v2, and Typst that tailors your resume, writes cover letters, scores job descriptions, and keeps track of everything you submit. 

I built this to stop paying $30 to $40 a month for AI resume tools that make up fake experience and spit out generic corporate fluff. Bring your own LLM, keep your data on your own machine, and get clean 1-page PDFs in a couple of minutes.

## What It Does

### 1. Three Workflows
* **Auto Generate:** Paste a job description and it compares it against your Master Resume, bio, and any extra reference notes you check off. It scores your fit before and after, generates a tailored 1-page PDF resume and cover letter, and shows you a diff of what changed.
* **Guided Q&A:** Runs a quick gap check first and asks 3 to 6 direct questions about things missing from your resume (like specific metrics or tools). You can save your answers back to your vault so future runs get smarter, then it generates the final resume and cover letter.
* **Resume Review & Match Score:** Grades your resume against a job description (or on its own). Breaks the score down across 4 categories, points out weak bullets with spots where you should add real numbers, lists missing keywords, and gives you the top 5 things to fix.

### 2. Code-Level Anti-Hallucination & Voice Checks
Prompting an AI not to lie isn't enough, so every output goes through Rust checks in `crates/forge-core/src/verify/` before a PDF is ever made:
* **Locked Facts:** The AI never writes your company names, job titles, dates, schools, degrees, or certs from scratch. It just picks IDs, and Rust pulls the real text straight from your `master_resume.yaml`.
* **Source Tracking:** Every bullet, skill, and cover letter paragraph has to cite where it came from in your vault, bio, reference docs, or Q&A answers.
* **Number & Metric Check:** Pulls every number, percentage, dollar amount, and date out of the generated text and checks that it actually exists in your source material.
* **Skill Allowlist:** Skills on your resume have to match something you actually have in your vault. Missing job keywords get routed to a missing skills list instead of being sneaked onto your resume.
* **Anti-Jargon Linter:** Catches overused AI buzzwords (unless you actually use them yourself), keeps cover letters to 3 short paragraphs max, and runs an automatic repair pass if the model messes up.

### 3. Bring Your Own LLM (4 Backends + Auto-Detect)
* **Open WebUI:** Auto-scans your saved URL plus ports 12000, 8080, and 3000. Supports both `/api/chat/completions` and `/openai/chat/completions`.
* **Ollama (Direct):** Connects straight to `http://127.0.0.1:11434/v1/chat/completions` with no API key needed.
* **Antigravity (`agy`):** Runs through the headless CLI with an option to set a custom binary path.
* **OpenRouter:** Connects to `https://openrouter.ai/api/v1/chat/completions` with schema support and response healing.

All providers support splitting models (a fast/cheap model for scoring, a better one for writing), searchable model dropdowns, and a quick connection test button.

### 4. Built-In PDF Compilation
* Uses embedded Typst (`typst`, `typst-pdf`, `typst-layout`, and bundled Libertinus Serif fonts) right inside the Rust binary. You don't need Python, LaTeX, or an external `typst.exe` installed.
* Automatically checks that your resume stays on 1 page and can run a trim pass if it spills over.

### 5. Application History & Backups
* Saves every run to local SQLite (`rusqlite`) and mirrors the files into clean folders at `~/ResumeForge/history/YYYY-MM-DD_<Company>_<Role>/` (PDFs, YAML, cover letter markdown, original job description, and audit data).
* Searchable History tab where you can pull up the exact resume, cover letter, JD, and interview notes for any company later.
* One-click `.zip` vault backup and restore (never includes your API keys).

## Screenshots
*Workspace Workbench | Settings & Auto-Detect | History & Interview Inspector*

## Installation (Windows)

Download the latest release from [GitHub Releases](https://github.com/bpf00010/ResumeForge/releases):
* `ResumeForge-1.0.0-windows-x64-setup.exe` (Standard Windows installer)
* `ResumeForge-1.0.0-windows-x64-portable.exe` (Standalone portable exe)

You can verify the download against `SHA256SUMS.txt` in PowerShell:
```powershell
Get-FileHash .\ResumeForge-1.0.0-windows-x64-portable.exe -Algorithm SHA256
