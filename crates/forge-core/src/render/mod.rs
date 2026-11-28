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
use crate::vault::{MasterResume, format_date_range};
use crate::verify::entity_lock::{
    GroundedText, VerifiedBullet, VerifiedCoverLetter, VerifiedExperience, VerifiedProject,
    VerifiedResume, VerifiedSkillCategory,
};

const RESUME_TEMPLATE: &str = include_str!("../../assets/templates/resume_classic.typ");
const COVER_LETTER_TEMPLATE: &str = include_str!("../../assets/templates/cover_letter.typ");

const MAIN_PATH: &str = "/main.typ";

/// Escape Typst special markup characters if interpolating raw text into Typst source.
pub fn escape_typst_markup(input: &str) -> String {
    let mut out = String::with_capacity(input.len() + 8);
    for ch in input.chars() {
        match ch {
            '\\' | '#' | '$' | '@' | '*' | '_' | '<' | '>' | '[' | ']' | '`' => {
                out.push('\\');
                out.push(ch);
            }
            _ => out.push(ch),
        }
    }
    out
}

/// Strictly display-only resume DTO passed to Typst.
/// Contains ZERO provenance metadata (`source_ids`, `primary_source_id`, internal IDs).
#[derive(Debug, Clone, Serialize)]
pub struct RenderBasics {
    pub full_name: String,
    pub headline: Option<String>,
    pub contact_items: Vec<String>,
}

#[derive(Debug, Clone, Serialize)]
pub struct RenderExperience {
    pub company: String,
    pub title: String,
    pub location: Option<String>,
    pub employment_type: Option<String>,
    pub date_range: Option<String>,
    pub bullets: Vec<String>,
}

#[derive(Debug, Clone, Serialize)]
pub struct RenderProject {
    pub name: String,
    pub subtitle_or_role: Option<String>,
    pub tech_stack: Option<String>,
    pub url: Option<String>,
    pub date_range: Option<String>,
    pub bullets: Vec<String>,
}

#[derive(Debug, Clone, Serialize)]
pub struct RenderEducation {
    pub institution: String,
    pub degree_line: Option<String>,
    pub location: Option<String>,
    pub date_range: Option<String>,
    pub gpa: Option<String>,
    pub honors_line: Option<String>,
}

#[derive(Debug, Clone, Serialize)]
pub struct RenderCertification {
    pub name: String,
    pub issuer: Option<String>,
    pub credential_code: Option<String>,
    pub date_display: Option<String>,
}

#[derive(Debug, Clone, Serialize)]
pub struct RenderSkillGroup {
    pub category: String,
    pub items_line: String,
}

#[derive(Debug, Clone, Serialize)]
pub struct RenderExtraEntry {
    pub title: String,
    pub subtitle: Option<String>,
    pub date_range: Option<String>,
    pub location: Option<String>,
    pub bullets: Vec<String>,
}

#[derive(Debug, Clone, Serialize)]
pub struct RenderExtraSection {
    pub title: String,
    pub entries: Vec<RenderExtraEntry>,
}

#[derive(Debug, Clone, Serialize)]
pub struct RenderResume {
    pub basics: RenderBasics,
    pub summary: Option<String>,
    pub experience: Vec<RenderExperience>,
    pub projects: Vec<RenderProject>,
    pub education: Vec<RenderEducation>,
    pub certifications: Vec<RenderCertification>,
    pub skills: Vec<RenderSkillGroup>,
    pub extra_sections: Vec<RenderExtraSection>,
    pub compact: bool,
    pub render_options: PdfRenderOptions,
}

#[derive(Debug, Clone, Serialize)]
pub struct RenderCoverLetter {
    pub full_name: String,
    pub contact_line: Option<String>,
    pub date: String,
    pub subject_line: Option<String>,
    pub greeting: String,
    pub paragraphs: Vec<String>,
    pub signoff: String,
}

impl RenderResume {
    pub fn from_verified(resume: &VerifiedResume, options: &PdfRenderOptions) -> Self {
        let mut contact_items = Vec::new();
        for opt in [
            resume.basics.location.as_deref(),
            resume.basics.phone.as_deref(),
            resume.basics.email.as_deref(),
            resume.basics.linkedin.as_deref(),
            resume.basics.github.as_deref(),
            resume.basics.website.as_deref(),
            resume.basics.work_authorization.as_deref(),
            resume.basics.clearance.as_deref(),
        ] {
            if let Some(val) = opt.map(str::trim).filter(|s| !s.is_empty()) {
                contact_items.push(val.to_string());
            }
        }

        let basics = RenderBasics {
            full_name: resume.basics.display_name(),
            headline: clean_opt(
                resume
                    .headline
                    .as_deref()
                    .or(resume.basics.headline.as_deref()),
            ),
            contact_items,
        };

        let summary = resume
            .summary
            .as_ref()
            .and_then(|g| clean_opt(Some(&g.text)));

        let experience = resume
            .experience
            .iter()
            .map(|e| RenderExperience {
                company: e.company.trim().to_string(),
                title: e.title.trim().to_string(),
                location: clean_opt(e.location.as_deref()),
                employment_type: clean_opt(e.employment_type.as_deref()),
                date_range: format_date_range(
                    Some(&e.start_date),
                    e.end_date.as_deref(),
                    e.is_current,
                ),
                bullets: e
                    .bullets
                    .iter()
                    .map(|b| b.text.trim().to_string())
                    .filter(|s| !s.is_empty())
                    .collect(),
            })
            .collect();

        let projects = resume
            .projects
            .iter()
            .map(|p| {
                let tech_joined = p
                    .technologies
                    .iter()
                    .map(|t| t.trim())
                    .filter(|t| !t.is_empty())
                    .collect::<Vec<_>>()
                    .join(", ");
                RenderProject {
                    name: p.name.trim().to_string(),
                    subtitle_or_role: clean_opt(p.subtitle_or_role.as_deref()),
                    tech_stack: if tech_joined.is_empty() {
                        None
                    } else {
                        Some(tech_joined)
                    },
                    url: clean_opt(p.url.as_deref()),
                    date_range: format_date_range(
                        p.start_date.as_deref(),
                        p.end_date.as_deref(),
                        false,
                    ),
                    bullets: p
                        .bullets
                        .iter()
                        .map(|b| b.text.trim().to_string())
                        .filter(|s| !s.is_empty())
                        .collect(),
                }
            })
            .collect();

        let education = resume
            .education
            .iter()
            .map(|ed| {
                let deg = ed.degree.trim();
                let fld = ed.field.as_deref().map(str::trim).unwrap_or("");
                let degree_line = match (deg.is_empty(), fld.is_empty()) {
                    (false, false) => Some(format!("{deg} in {fld}")),
                    (false, true) => Some(deg.to_string()),
                    (true, false) => Some(fld.to_string()),
                    (true, true) => None,
                };
                let honors_joined = ed
                    .honors_or_coursework
                    .iter()
                    .map(|h| h.trim())
                    .filter(|h| !h.is_empty())
                    .collect::<Vec<_>>()
                    .join(", ");
                RenderEducation {
                    institution: ed.institution.trim().to_string(),
                    degree_line,
                    location: clean_opt(ed.location.as_deref()),
                    date_range: format_date_range(
                        ed.start_date.as_deref(),
                        ed.end_date.as_deref(),
                        false,
                    ),
                    gpa: clean_opt(ed.gpa.as_deref()),
                    honors_line: if honors_joined.is_empty() {
                        None
                    } else {
                        Some(honors_joined)
                    },
                }
            })
            .collect();

        let certifications = resume
            .certifications
            .iter()
            .map(|c| {
                let date_parts: Vec<&str> = [
                    c.date.as_deref(),
                    c.expiry_date.as_deref(),
                    c.status.as_deref(),
                ]
                .into_iter()
                .flatten()
                .map(str::trim)
                .filter(|s| !s.is_empty())
                .collect();
                RenderCertification {
                    name: c.name.trim().to_string(),
                    issuer: clean_opt(c.issuer.as_deref()),
                    credential_code: clean_opt(c.credential_id.as_deref()),
                    date_display: if date_parts.is_empty() {
                        None
                    } else {
                        Some(date_parts.join(" · "))
                    },
                }
            })
            .collect();

        let skills = resume
            .skills
            .iter()
            .filter_map(|s| {
                let items_line = s
                    .items
                    .iter()
                    .map(|i| i.trim())
                    .filter(|i| !i.is_empty())
                    .collect::<Vec<_>>()
                    .join(", ");
                if items_line.is_empty() {
                    None
                } else {
                    Some(RenderSkillGroup {
                        category: s.category.trim().to_string(),
                        items_line,
                    })
                }
            })
            .collect();

        let mut extra_sections = Vec::new();
        if !resume.awards.is_empty() {
            extra_sections.push(RenderExtraSection {
                title: "Awards & Honors".into(),
                entries: resume
                    .awards
                    .iter()
                    .map(|a| RenderExtraEntry {
                        title: a.title.trim().to_string(),
                        subtitle: clean_opt(a.issuer.as_deref()),
                        date_range: clean_opt(a.date.as_deref()),
                        location: None,
                        bullets: a
                            .description
                            .as_deref()
                            .map(str::trim)
                            .filter(|s| !s.is_empty())
                            .map(|s| vec![s.to_string()])
                            .unwrap_or_default(),
                    })
                    .collect(),
            });
        }
        if !resume.leadership_and_volunteer.is_empty() {
            extra_sections.push(RenderExtraSection {
                title: "Leadership & Volunteer".into(),
                entries: resume
                    .leadership_and_volunteer
                    .iter()
                    .map(|v| RenderExtraEntry {
                        title: v.organization.trim().to_string(),
                        subtitle: clean_opt(Some(&v.role)),
                        date_range: format_date_range(
                            v.start_date.as_deref(),
                            v.end_date.as_deref(),
                            false,
                        ),
                        location: clean_opt(v.location.as_deref()),
                        bullets: v
                            .bullets
                            .iter()
                            .map(|b| b.text.trim().to_string())
                            .filter(|s| !s.is_empty())
                            .collect(),
                    })
                    .collect(),
            });
        }
        if !resume.publications.is_empty() {
            extra_sections.push(RenderExtraSection {
                title: "Publications".into(),
                entries: resume
                    .publications
                    .iter()
                    .map(|p| RenderExtraEntry {
                        title: p.title.trim().to_string(),
                        subtitle: clean_opt(p.venue.as_deref()),
                        date_range: clean_opt(p.date.as_deref()),
                        location: clean_opt(p.url.as_deref()),
                        bullets: clean_opt(p.authors.as_deref())
                            .map(|a| vec![a])
                            .unwrap_or_default(),
                    })
                    .collect(),
            });
        }
        if !resume.languages.is_empty() {
            let line = resume
                .languages
                .iter()
                .filter_map(|l| {
                    let lang = l.language.trim();
                    if lang.is_empty() {
                        return None;
                    }
                    match clean_opt(l.proficiency.as_deref()) {
                        Some(prof) => Some(format!("{lang} ({prof})")),
                        None => Some(lang.to_string()),
                    }
                })
                .collect::<Vec<_>>()
                .join(", ");
            if !line.is_empty() {
                extra_sections.push(RenderExtraSection {
                    title: "Languages".into(),
                    entries: vec![RenderExtraEntry {
                        title: line,
                        subtitle: None,
                        date_range: None,
                        location: None,
                        bullets: vec![],
                    }],
                });
            }
        }

        Self {
            basics,
            summary,
            experience,
            projects,
            education,
            certifications,
            skills,
            extra_sections,
            compact: resume.compact,
            render_options: options.clone(),
        }
    }
}

impl RenderCoverLetter {
    pub fn from_verified(cl: &VerifiedCoverLetter) -> Self {
        let contact_parts: Vec<&str> = [
            cl.basics.location.as_deref(),
            cl.basics.email.as_deref(),
            cl.basics.phone.as_deref(),
            cl.basics.linkedin.as_deref(),
        ]
        .into_iter()
        .flatten()
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .collect();

        let subject = match (cl.role.trim().is_empty(), cl.company.trim().is_empty()) {
            (false, false) => Some(format!("Re: {} at {}", cl.role.trim(), cl.company.trim())),
            (false, true) => Some(format!("Re: {}", cl.role.trim())),
            (true, false) => Some(format!("Re: {}", cl.company.trim())),
            (true, true) => None,
        };

        Self {
            full_name: cl.basics.display_name(),
            contact_line: if contact_parts.is_empty() {
                None
            } else {
                Some(contact_parts.join("  |  "))
            },
            date: cl.date.trim().to_string(),
            subject_line: subject,
            greeting: cl.greeting.trim().to_string(),
            paragraphs: cl
                .paragraphs
                .iter()
                .map(|p| p.text.trim().to_string())
                .filter(|s| !s.is_empty())
                .collect(),
            signoff: cl.signoff.trim().to_string(),
        }
    }
}

fn clean_opt(opt: Option<&str>) -> Option<String> {
    opt.map(str::trim)
        .filter(|s| !s.is_empty())
        .map(ToString::to_string)
}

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

/// Compile a verified resume into PDF bytes using in-process Typst with default options.
pub fn render_resume_pdf(resume: &VerifiedResume) -> Result<RenderedPdf> {
    render_resume_pdf_with_options(resume, &PdfRenderOptions::default())
}

/// Compile a verified resume into PDF bytes using strictly display-only `RenderResume`.
pub fn render_resume_pdf_with_options(
    resume: &VerifiedResume,
    options: &PdfRenderOptions,
) -> Result<RenderedPdf> {
    let display = RenderResume::from_verified(resume, options);
    compile_json_template(RESUME_TEMPLATE, "/resume.json", &display, resume.compact)
}

/// Compile a verified resume and enforce the 1-page rule.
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

/// Compile a preview directly from the user's `MasterResume` using `PdfRenderOptions`.
pub fn compile_sample_resume_pdf(
    master: &MasterResume,
    options: &PdfRenderOptions,
) -> Result<RenderedPdf> {
    let verified = VerifiedResume {
        basics: master.basics.clone(),
        headline: master.basics.headline.clone(),
        summary: master.basics.summary.clone().map(|s| GroundedText {
            text: s,
            source_ids: vec!["sum_01".into()],
        }),
        experience: master
            .experience
            .iter()
            .map(|e| VerifiedExperience {
                id: e.id.clone(),
                company: e.company.clone(),
                title: e.title.clone(),
                location: e.location.clone(),
                employment_type: e.employment_type.clone(),
                start_date: e.start_date.clone(),
                end_date: e.end_date.clone(),
                is_current: e.is_current,
                bullets: e
                    .bullets
                    .iter()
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
            .map(|p| VerifiedProject {
                id: p.id.clone(),
                name: p.name.clone(),
                subtitle_or_role: p.subtitle_or_role.clone(),
                url: p.url.clone(),
                technologies: p.technologies.clone(),
                start_date: p.start_date.clone(),
                end_date: p.end_date.clone(),
                bullets: p
                    .bullets
                    .iter()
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
        awards: master.awards.clone(),
        leadership_and_volunteer: master.leadership_and_volunteer.clone(),
        publications: master.publications.clone(),
        languages: master.languages.clone(),
        compact: false,
    };
    render_resume_with_options(&verified, options)
}

/// Compile a verified cover letter into PDF bytes using strictly display-only `RenderCoverLetter`.
pub fn render_cover_letter_pdf(cl: &VerifiedCoverLetter) -> Result<RenderedPdf> {
    let display = RenderCoverLetter::from_verified(cl);
    compile_json_template(COVER_LETTER_TEMPLATE, "/cover_letter.json", &display, false)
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
    use crate::vault::import::extract_pdf_text;
    use crate::vault::{AwardEntry, sample_master_resume};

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
                text: format!(
                    "Maintained production Linux telemetry agents and automated rollout scripts #{i} across bare-metal nodes with full observability."
                ),
                source_ids: vec!["exp_01_b2".into()],
                primary_source_id: Some("exp_01_b2".into()),
            });
        }
        VerifiedResume {
            basics: master.basics.clone(),
            headline: master.basics.headline.clone(),
            summary: master.basics.summary.clone().map(|s| GroundedText {
                text: s,
                source_ids: vec!["sum_01".into()],
            }),
            experience: vec![VerifiedExperience {
                id: "exp_01".into(),
                company: master.experience[0].company.clone(),
                title: master.experience[0].title.clone(),
                location: master.experience[0].location.clone(),
                employment_type: master.experience[0].employment_type.clone(),
                start_date: master.experience[0].start_date.clone(),
                end_date: master.experience[0].end_date.clone(),
                is_current: master.experience[0].is_current,
                bullets,
            }],
            projects: vec![VerifiedProject {
                id: "proj_01".into(),
                name: master.projects[0].name.clone(),
                subtitle_or_role: master.projects[0].subtitle_or_role.clone(),
                url: master.projects[0].url.clone(),
                technologies: master.projects[0].technologies.clone(),
                start_date: master.projects[0].start_date.clone(),
                end_date: master.projects[0].end_date.clone(),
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
            awards: master.awards.clone(),
            leadership_and_volunteer: master.leadership_and_volunteer.clone(),
            publications: master.publications.clone(),
            languages: master.languages.clone(),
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
        assert!(
            rendered.warnings.is_empty(),
            "warnings: {:?}",
            rendered.warnings
        );
    }

    #[test]
    fn pdf_leak_regression_zero_provenance_leaks_and_safe_special_chars() {
        let mut resume = sample_verified_resume(0);
        resume.basics.name = String::new();
        resume.basics.first_name = Some("Jordan".into());
        resume.basics.middle_name = Some("".into());
        resume.basics.last_name = Some("Mercer".into());
        resume.summary = Some(GroundedText {
            text: "Built C# and Rust tooling saving $10k/yr at 100% uptime.".into(),
            source_ids: vec!["ref_02".into()],
        });
        resume.experience[0].bullets[0] = VerifiedBullet {
            text: "Migrated C#/.NET & Rust agents handling $10k budgets at 100% reliability."
                .into(),
            source_ids: vec!["exp_01_b1".into(), "ref_02".into()],
            primary_source_id: Some("ref_02".into()),
        };
        resume.awards.push(AwardEntry {
            id: "award_01".into(),
            title: "Systems Reliability Award".into(),
            issuer: Some("Northstar".into()),
            date: Some("2025".into()),
            description: None,
        });

        let display = RenderResume::from_verified(&resume, &PdfRenderOptions::default());
        let json_str = serde_json::to_string(&display).unwrap();
        assert!(!json_str.contains("source_ids"));
        assert!(!json_str.contains("primary_source_id"));
        assert!(!json_str.contains("ref_02"));

        let rendered = render_resume_with_page_check(&resume).unwrap();
        let pdf_text = extract_pdf_text(&rendered.bytes).unwrap();

        assert!(pdf_text.contains("Jordan Mercer"), "missing header name: {pdf_text}");
        assert!(!pdf_text.contains("Jordan  Mercer"), "double space in name: {pdf_text}");
        assert!(pdf_text.contains("jordan.mercer@example.com"), "missing contact email: {pdf_text}");
        assert!(pdf_text.contains("C#"), "missing C#: {pdf_text}");
        assert!(pdf_text.contains("$10k"), "missing $10k: {pdf_text}");
        assert!(pdf_text.contains("100%"), "missing 100%: {pdf_text}");
        assert!(pdf_text.contains("Systems Reliability Award"), "missing award: {pdf_text}");

        for forbidden in [
            "source_ids",
            "primary_source_id",
            "text:",
            "Imported Role",
            "Verify Company",
            "YYYY-MM",
        ] {
            assert!(
                !pdf_text.contains(forbidden),
                "leaked forbidden substring '{forbidden}' into PDF text:\n{pdf_text}"
            );
        }
    }

    #[test]
    fn detects_overflow_beyond_one_page() {
        let bloated = sample_verified_resume(60);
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
        let text = extract_pdf_text(&rendered.bytes).unwrap();
        assert!(!text.contains("source_ids"));
        assert!(!text.contains("text:"));
    }
}
