use std::collections::HashMap;
use std::sync::OnceLock;

use serde::Serialize;
use typst::diag::{FileError, FileResult, Warned};
use typst::foundations::{Bytes, Datetime};
use typst::syntax::{FileId, RootedPath, Source, VirtualPath, VirtualRoot};
use typst::text::{Font, FontBook};
use typst::utils::LazyHash;
use typst::{Library, LibraryExt, World};
use typst_layout::PagedDocument;
use typst_pdf::PdfOptions;

use crate::error::{ForgeError, Result};
use crate::settings::{OnePagePolicy, PdfRenderOptions};
use crate::vault::MasterResume;
use crate::verify::entity_lock::{
    GroundedText, VerifiedBullet, VerifiedCoverLetter, VerifiedExperience, VerifiedProject,
    VerifiedResume, VerifiedSkillCategory,
};

const RESUME_TEMPLATE: &str = include_str!("../../assets/templates/resume_classic.typ");
const COVER_LETTER_TEMPLATE: &str = include_str!("../../assets/templates/cover_letter.typ");

const MAIN_PATH: &str = "/main.typ";

fn project_file_id(path: &str) -> FileId {
    FileId::new(RootedPath::new(
        VirtualRoot::Project,
        VirtualPath::new(path).expect("valid virtual path"),
    ))
}

fn shared_library() -> &'static LazyHash<Library> {
    static LIB: OnceLock<LazyHash<Library>> = OnceLock::new();
    LIB.get_or_init(|| LazyHash::new(Library::builder().build()))
}

fn shared_fonts() -> &'static (LazyHash<FontBook>, Vec<Font>) {
    static FONTS: OnceLock<(LazyHash<FontBook>, Vec<Font>)> = OnceLock::new();
    FONTS.get_or_init(|| {
        let fonts: Vec<Font> = typst_assets::fonts()
            .flat_map(|data| Font::iter(Bytes::new(data)))
            .collect();
        let book = FontBook::from_fonts(&fonts);
        (LazyHash::new(book), fonts)
    })
}

struct ForgeWorld {
    entrypoint: FileId,
    entrypoint_source: Source,
    data_files: HashMap<FileId, Bytes>,
}

impl ForgeWorld {
    fn new(template: &str, json_vpath: &str, json_bytes: Vec<u8>) -> Self {
        let entrypoint = project_file_id(MAIN_PATH);
        let entrypoint_source = Source::new(entrypoint, template.to_string());
        let mut data_files = HashMap::new();
        data_files.insert(project_file_id(json_vpath), Bytes::new(json_bytes));
        Self {
            entrypoint,
            entrypoint_source,
            data_files,
        }
    }
}

impl World for ForgeWorld {
    fn library(&self) -> &LazyHash<Library> {
        shared_library()
    }

    fn book(&self) -> &LazyHash<FontBook> {
        &shared_fonts().0
    }

    fn main(&self) -> FileId {
        self.entrypoint
    }

    fn source(&self, id: FileId) -> FileResult<Source> {
        if id == self.entrypoint {
            return Ok(self.entrypoint_source.clone());
        }
        Err(FileError::NotFound(id.vpath().get_without_slash().into()))
    }

    fn file(&self, id: FileId) -> FileResult<Bytes> {
        if let Some(bytes) = self.data_files.get(&id) {
            return Ok(bytes.clone());
        }
        Err(FileError::NotFound(id.vpath().get_without_slash().into()))
    }

    fn font(&self, index: usize) -> Option<Font> {
        shared_fonts().1.get(index).cloned()
    }

    fn today(&self, _offset: Option<typst::foundations::Duration>) -> Option<Datetime> {
        None
    }
}

#[derive(Debug, Clone, Serialize)]
pub struct RenderedPdf {
    pub bytes: Vec<u8>,
    pub page_count: usize,
    pub exceeds_one_page: bool,
    pub compact_applied: bool,
    pub warnings: Vec<String>,
}

#[derive(Serialize)]
struct ResumeRenderEnvelope<'a> {
    #[serde(flatten)]
    resume: &'a VerifiedResume,
    render_options: &'a PdfRenderOptions,
}

/// Compile a verified resume into PDF bytes using in-process Typst with default options.
pub fn render_resume_pdf(resume: &VerifiedResume) -> Result<RenderedPdf> {
    render_resume_pdf_with_options(resume, &PdfRenderOptions::default())
}

/// Compile a verified resume into PDF bytes using explicit `PdfRenderOptions`.
pub fn render_resume_pdf_with_options(
    resume: &VerifiedResume,
    options: &PdfRenderOptions,
) -> Result<RenderedPdf> {
    let envelope = ResumeRenderEnvelope {
        resume,
        render_options: options,
    };
    compile_json_template(RESUME_TEMPLATE, "/resume.json", &envelope, resume.compact)
}

/// Compile a verified resume and enforce the 1-page rule:
/// if the initial render exceeds 1 page, automatically retry with `compact = true`.
pub fn render_resume_with_page_check(resume: &VerifiedResume) -> Result<RenderedPdf> {
    render_resume_with_options(resume, &PdfRenderOptions::default())
}

pub fn render_resume_with_options(
    resume: &VerifiedResume,
    options: &PdfRenderOptions,
) -> Result<RenderedPdf> {
    let first = render_resume_pdf_with_options(resume, options)?;
    if first.page_count <= 1 || resume.compact || options.one_page_policy == OnePagePolicy::Warn {
        return Ok(first);
    }
    let mut compact_resume = resume.clone();
    compact_resume.compact = true;
    render_resume_pdf_with_options(&compact_resume, options)
}

/// Compile a sample preview directly from the user's `MasterResume` using `PdfRenderOptions`.
pub fn compile_sample_resume_pdf(
    master: &MasterResume,
    options: &PdfRenderOptions,
) -> Result<RenderedPdf> {
    let verified = VerifiedResume {
        basics: master.basics.clone(),
        headline: master.basics.headline.clone(),
        summary: master.basics.summary.clone().map(|s| GroundedText {
            text: s,
            source_ids: vec!["basics_summary".into()],
        }),
        experience: master
            .experience
            .iter()
            .take(3)
            .map(|e| VerifiedExperience {
                id: e.id.clone(),
                company: e.company.clone(),
                title: e.title.clone(),
                location: e.location.clone(),
                start_date: e.start_date.clone(),
                end_date: e.end_date.clone(),
                bullets: e
                    .bullets
                    .iter()
                    .take(4)
                    .map(|b| VerifiedBullet {
                        text: b.text.clone(),
                        source_ids: vec![b.id.clone()],
                        primary_source_id: Some(b.id.clone()),
                    })
                    .collect(),
            })
            .collect(),
        projects: master
            .projects
            .iter()
            .take(2)
            .map(|p| VerifiedProject {
                id: p.id.clone(),
                name: p.name.clone(),
                url: p.url.clone(),
                technologies: p.technologies.clone(),
                bullets: p
                    .bullets
                    .iter()
                    .take(2)
                    .map(|b| VerifiedBullet {
                        text: b.text.clone(),
                        source_ids: vec![b.id.clone()],
                        primary_source_id: Some(b.id.clone()),
                    })
                    .collect(),
            })
            .collect(),
        education: master.education.clone(),
        certifications: master.certifications.clone(),
        skills: master
            .skills
            .iter()
            .map(|s| VerifiedSkillCategory {
                category: s.category.clone(),
                items: s.items.clone(),
            })
            .collect(),
        compact: false,
    };
    render_resume_with_options(&verified, options)
}

/// Compile a verified cover letter into PDF bytes using in-process Typst.
pub fn render_cover_letter_pdf(cl: &VerifiedCoverLetter) -> Result<RenderedPdf> {
    compile_json_template(COVER_LETTER_TEMPLATE, "/cover_letter.json", cl, false)
}

/// Inspect PDF page count via `lopdf` for external or generated PDF bytes.
pub fn count_pdf_pages_lopdf(pdf_bytes: &[u8]) -> Result<usize> {
    let doc = lopdf::Document::load_mem(pdf_bytes)
        .map_err(|e| ForgeError::Render(format!("lopdf failed to inspect PDF: {e}")))?;
    Ok(doc.get_pages().len())
}

fn compile_json_template<T: Serialize>(
    template: &str,
    json_vpath: &str,
    payload: &T,
    compact_applied: bool,
) -> Result<RenderedPdf> {
    let json_bytes = serde_json::to_vec(payload)?;
    let world = ForgeWorld::new(template, json_vpath, json_bytes);
    let Warned { output, warnings } = typst::compile::<PagedDocument>(&world);
    let doc = output.map_err(|diags| {
        let joined = diags
            .iter()
            .map(|d| d.message.to_string())
            .collect::<Vec<_>>()
            .join("; ");
        ForgeError::Render(format!("typst compile failed: {joined}"))
    })?;

    let page_count = doc.pages().len();
    let pdf_bytes = typst_pdf::pdf(&doc, &PdfOptions::default()).map_err(|diags| {
        let joined = diags
            .iter()
            .map(|d| d.message.to_string())
            .collect::<Vec<_>>()
            .join("; ");
        ForgeError::Render(format!("typst pdf export failed: {joined}"))
    })?;

    // Cross-verify page count via lopdf as defense-in-depth
    let lopdf_count = count_pdf_pages_lopdf(&pdf_bytes).unwrap_or(page_count);
    let final_count = page_count.max(lopdf_count);

    let warning_msgs = warnings
        .into_iter()
        .map(|w| w.message.to_string())
        .collect();

    Ok(RenderedPdf {
        bytes: pdf_bytes,
        page_count: final_count,
        exceeds_one_page: final_count > 1,
        compact_applied,
        warnings: warning_msgs,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::vault::sample_master_resume;
    use crate::verify::entity_lock::{
        GroundedText, VerifiedBullet, VerifiedExperience, VerifiedProject, VerifiedSkillCategory,
    };

    fn sample_verified_resume(extra_bullets: usize) -> VerifiedResume {
        let master = sample_master_resume();
        let mut bullets: Vec<VerifiedBullet> = master.experience[0]
            .bullets
            .iter()
            .map(|b| VerifiedBullet {
                text: b.text.clone(),
                source_ids: vec![b.id.clone()],
                primary_source_id: Some(b.id.clone()),
            })
            .collect();
        for i in 0..extra_bullets {
            bullets.push(VerifiedBullet {
                text: format!("Maintained production Linux telemetry agents and automated rollout scripts #{i} across bare-metal nodes with full observability."),
                source_ids: vec!["exp_01_b2".into()],
                primary_source_id: Some("exp_01_b2".into()),
            });
        }
        VerifiedResume {
            basics: master.basics.clone(),
            headline: master.basics.headline.clone(),
            summary: master.basics.summary.clone().map(|s| GroundedText {
                text: s,
                source_ids: vec!["basics_summary".into()],
            }),
            experience: vec![VerifiedExperience {
                id: "exp_01".into(),
                company: master.experience[0].company.clone(),
                title: master.experience[0].title.clone(),
                location: master.experience[0].location.clone(),
                start_date: master.experience[0].start_date.clone(),
                end_date: master.experience[0].end_date.clone(),
                bullets,
            }],
            projects: vec![VerifiedProject {
                id: "proj_01".into(),
                name: master.projects[0].name.clone(),
                url: master.projects[0].url.clone(),
                technologies: master.projects[0].technologies.clone(),
                bullets: vec![VerifiedBullet {
                    text: master.projects[0].bullets[0].text.clone(),
                    source_ids: vec!["proj_01_b1".into()],
                    primary_source_id: Some("proj_01_b1".into()),
                }],
            }],
            education: master.education.clone(),
            certifications: master.certifications.clone(),
            skills: master
                .skills
                .iter()
                .map(|s| VerifiedSkillCategory {
                    category: s.category.clone(),
                    items: s.items.clone(),
                })
                .collect(),
            compact: false,
        }
    }

    #[test]
    fn renders_one_page_ats_pdf_in_process_without_warnings() {
        let resume = sample_verified_resume(0);
        let rendered = render_resume_with_page_check(&resume).unwrap();
        assert!(rendered.bytes.starts_with(b"%PDF-"));
        assert_eq!(rendered.page_count, 1);
        assert!(!rendered.exceeds_one_page);
        assert!(rendered.warnings.is_empty(), "warnings: {:?}", rendered.warnings);
    }

    #[test]
    fn detects_overflow_beyond_one_page() {
        let bloated = sample_verified_resume(35);
        let rendered = render_resume_with_page_check(&bloated).unwrap();
        assert!(rendered.page_count > 1);
        assert!(rendered.exceeds_one_page);
        assert!(rendered.compact_applied);
    }

    #[test]
    fn renders_cover_letter_pdf_in_process() {
        let master = sample_master_resume();
        let cl = VerifiedCoverLetter {
            basics: master.basics,
            company: "Northwind".into(),
            role: "Senior Rust Engineer".into(),
            date: "2026-11-28".into(),
            greeting: "Hello Hiring Team,".into(),
            paragraphs: vec![
                GroundedText {
                    text: "At Northstar Telemetry, I built a Rust log ingestion daemon processing 45,000 events/sec with 38% lower memory usage.".into(),
                    source_ids: vec!["exp_01_b1".into()],
                },
                GroundedText {
                    text: "I also migrated 14 internal SQLite and PostgreSQL analytics pipelines to WAL-mode migrations with zero downtime.".into(),
                    source_ids: vec!["exp_01_b3".into()],
                },
            ],
            signoff: "Sincerely,\nJordan Mercer".into(),
        };
        let rendered = render_cover_letter_pdf(&cl).unwrap();
        assert!(rendered.bytes.starts_with(b"%PDF-"));
        assert_eq!(rendered.page_count, 1);
    }
}
