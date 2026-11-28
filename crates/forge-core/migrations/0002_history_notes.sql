-- ResumeForge v2: add interview_notes column to applications for cross-reference inspector.
ALTER TABLE applications ADD COLUMN interview_notes TEXT NOT NULL DEFAULT '';
