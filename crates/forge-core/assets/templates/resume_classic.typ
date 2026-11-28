// ResumeForge classic ATS-friendly resume template (modeled after rendercv classic / ferrocv)
// Uses bundled Libertinus Serif from typst-assets for deterministic offline rendering.

#let data = json("/resume.json")

#let opt(d, k) = if type(d) == dictionary and k in d { d.at(k) } else { none }
#let nz(s) = if s == none or s == "" { none } else { s }
#let items(d, k) = {
  let v = opt(d, k)
  if v != none and type(v) == array { v } else { () }
}
#let join_present(parts, sep) = {
  let kept = parts.filter(p => p != none and p != "")
  if kept.len() == 0 { "" } else { kept.join(sep) }
}

#let compact = opt(data, "compact") == true
#let opts = opt(data, "render_options")
#let opt_num(d, k, fallback) = {
  let v = opt(d, k)
  if type(v) == int or type(v) == float { v } else { fallback }
}
#let base_pt = opt_num(opts, "font_size_pt", 10.0)
#let base_mx = opt_num(opts, "margin_x_in", 0.65)
#let base_my = opt_num(opts, "margin_y_in", 0.55)
#let base_sec = opt_num(opts, "section_spacing_pt", 11.0)

#let body_size = if compact { (base_pt - 0.5) * 1pt } else { base_pt * 1pt }
#let margin_y = if compact { calc.max(0.35, base_my - 0.1) * 1in } else { base_my * 1in }
#let margin_x = if compact { calc.max(0.45, base_mx - 0.1) * 1in } else { base_mx * 1in }
#let sec_above = if compact { calc.max(6.0, base_sec - 3.0) * 1pt } else { base_sec * 1pt }
#let sec_below = if compact { 2pt } else { 3pt }

#set page(paper: "us-letter", margin: (x: margin_x, y: margin_y), numbering: none)
#set text(font: "Libertinus Serif", size: body_size, fill: rgb("#111111"))
#set par(justify: false, leading: 0.52em, spacing: 0.52em)
#set list(indent: 6pt, body-indent: 5pt, spacing: if compact { 0.35em } else { 0.45em })

#let accent = rgb("#1B4965")

#let section(title, body) = {
  v(sec_above)
  block(sticky: true, width: 100%, {
    text(weight: "bold", size: 10.5pt, tracking: 0.5pt, fill: accent)[#upper(title)]
    v(1.5pt)
    line(length: 100%, stroke: 0.6pt + accent)
  })
  v(sec_below)
  body
}

#let entry_head(left_title, right_meta, sub_left, sub_right) = block(sticky: true, width: 100%, {
  grid(
    columns: (1fr, auto),
    align: (left, right),
    if left_title != none { text(weight: "bold")[#left_title] } else { [] },
    if right_meta != none { text(size: 9.2pt, style: "italic")[#right_meta] } else { [] },
  )
  if sub_left != none or sub_right != none {
    v(1pt)
    grid(
      columns: (1fr, auto),
      align: (left, right),
      if sub_left != none { text(size: 9.5pt, style: "italic")[#sub_left] } else { [] },
      if sub_right != none { text(size: 9pt, fill: rgb("#444444"))[#sub_right] } else { [] },
    )
  }
})

// --- Header ---
#let basics = opt(data, "basics")
#if basics != none {
  let name = nz(opt(basics, "name"))
  if name != none {
    align(center, text(size: 19pt, weight: "bold", fill: rgb("#111111"))[#name])
  }
  let headline = nz(opt(basics, "headline"))
  if headline != none {
    v(1pt)
    align(center, text(size: 10.5pt, fill: accent)[#headline])
  }
  let contact = join_present(
    (
      nz(opt(basics, "location")),
      nz(opt(basics, "email")),
      nz(opt(basics, "phone")),
      nz(opt(basics, "linkedin")),
      nz(opt(basics, "github")),
      nz(opt(basics, "website")),
    ),
    "  |  ",
  )
  if contact != "" {
    v(2pt)
    align(center, text(size: 9pt, fill: rgb("#333333"))[#contact])
  }
}

// --- Summary ---
#let summary = nz(opt(data, "summary"))
#if summary != none {
  section("Summary", [#summary])
}

// --- Experience ---
#let experience = items(data, "experience")
#if experience.len() > 0 {
  section("Experience", {
    for (i, exp) in experience.enumerate() {
      let role = nz(opt(exp, "title"))
      let company = nz(opt(exp, "company"))
      let dates = join_present((nz(opt(exp, "start_date")), nz(opt(exp, "end_date"))), " – ")
      let loc = nz(opt(exp, "location"))
      block(width: 100%, {
        entry_head(company, dates, role, loc)
        let bullets = items(exp, "bullets").filter(b => nz(b) != none)
        if bullets.len() > 0 {
          v(2pt)
          list(..bullets.map(b => [#b]))
        }
      })
      if i < experience.len() - 1 { v(if compact { 3pt } else { 5pt }) }
    }
  })
}

// --- Projects ---
#let projects = items(data, "projects")
#if projects.len() > 0 {
  section("Projects", {
    for (i, proj) in projects.enumerate() {
      let pname = nz(opt(proj, "name"))
      let tech = items(proj, "technologies").filter(t => nz(t) != none)
      let right = if tech.len() > 0 { tech.join(", ") } else { nz(opt(proj, "url")) }
      block(width: 100%, {
        entry_head(pname, right, none, none)
        let bullets = items(proj, "bullets").filter(b => nz(b) != none)
        if bullets.len() > 0 {
          v(2pt)
          list(..bullets.map(b => [#b]))
        }
      })
      if i < projects.len() - 1 { v(if compact { 2.5pt } else { 4pt }) }
    }
  })
}

// --- Skills ---
#let skills = items(data, "skills")
#if skills.len() > 0 {
  section("Technical Skills", {
    for cat in skills {
      let cname = nz(opt(cat, "category"))
      let vals = items(cat, "items").filter(s => nz(s) != none)
      if vals.len() > 0 {
        if cname != none {
          text(weight: "bold")[#cname:]
          [ #vals.join(", ")]
        } else {
          [#vals.join(", ")]
        }
        linebreak()
      }
    }
  })
}

// --- Education ---
#let education = items(data, "education")
#if education.len() > 0 {
  section("Education", {
    for (i, edu) in education.enumerate() {
      let inst = nz(opt(edu, "institution"))
      let deg = join_present((nz(opt(edu, "degree")), nz(opt(edu, "field"))), " in ")
      let dates = join_present((nz(opt(edu, "start_date")), nz(opt(edu, "end_date"))), " – ")
      let gpa = nz(opt(edu, "gpa"))
      let sub_right = if gpa != none { "GPA: " + gpa } else { nz(opt(edu, "location")) }
      block(width: 100%, {
        entry_head(inst, dates, if deg != "" { deg } else { none }, sub_right)
      })
      if i < education.len() - 1 { v(3pt) }
    }
  })
}

// --- Certifications ---
#let certs = items(data, "certifications")
#if certs.len() > 0 {
  section("Certifications", {
    for cert in certs {
      let cname = nz(opt(cert, "name"))
      let issuer = nz(opt(cert, "issuer"))
      let date = nz(opt(cert, "date"))
      let line_left = join_present((cname, issuer), " — ")
      if line_left != "" {
        grid(
          columns: (1fr, auto),
          align: (left, right),
          [#line_left],
          if date != none { text(size: 9pt, style: "italic")[#date] } else { [] },
        )
      }
    }
  })
}
