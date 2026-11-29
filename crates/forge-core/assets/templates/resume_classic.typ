// ResumeForge classic ATS-friendly resume template
// Operates strictly on display-only RenderResume JSON (plain strings only — zero provenance structs).

#let data = json("/resume.json")

#let opt(d, k) = if type(d) == dictionary and k in d { d.at(k) } else { none }
#let nz(s) = {
  if s == none or type(s) != str {
    none
  } else {
    let t = str(s).trim()
    let low = lower(t)
    if t == "" or low == "none" or low == "n/a" or low == "na" or low == "null" {
      none
    } else {
      t
    }
  }
}
#let norm_date(d) = {
  let v = nz(d)
  if v == none { none } else { v.replace(" -- ", " – ").replace(" - ", " – ") }
}
#let items(d, k) = {
  let v = opt(d, k)
  if v != none and type(v) == array { v } else { () }
}
#let join_present(parts, sep) = {
  let kept = parts.filter(p => nz(p) != none)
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
    if nz(left_title) != none { text(weight: "bold")[#left_title] } else { [] },
    if nz(right_meta) != none { text(size: 9.2pt, style: "italic")[#right_meta] } else { [] },
  )
  if nz(sub_left) != none or nz(sub_right) != none {
    v(1pt)
    grid(
      columns: (1fr, auto),
      align: (left, right),
      if nz(sub_left) != none { text(size: 9.5pt, style: "italic")[#sub_left] } else { [] },
      if nz(sub_right) != none { text(size: 9pt, fill: rgb("#444444"))[#sub_right] } else { [] },
    )
  }
})

// --- Header ---
#let basics = opt(data, "basics")
#if basics != none {
  let full_name = nz(opt(basics, "full_name"))
  if full_name != none {
    align(center, text(size: 19pt, weight: "bold", fill: rgb("#111111"))[#full_name])
  }
  let headline = nz(opt(basics, "headline"))
  if headline != none {
    v(1pt)
    align(center, text(size: 10.5pt, fill: accent)[#headline])
  }
  let contact_items = items(basics, "contact_items").map(c => nz(c)).filter(c => c != none)
  if contact_items.len() > 0 {
    v(2pt)
    align(center, text(size: 9pt, fill: rgb("#333333"))[#contact_items.map(c => box[#str(c)]).join([  |  ])])
  }
}

// --- Summary ---
#let summary = nz(opt(data, "summary"))
#if summary != none {
  section("Summary", [#str(summary)])
}

// --- Experience ---
#let experience = items(data, "experience")
#if experience.len() > 0 {
  section("Experience", {
    for (i, exp) in experience.enumerate() {
      let company = nz(opt(exp, "company"))
      let title = nz(opt(exp, "title"))
      let emp_type = nz(opt(exp, "employment_type"))
      let role_line = join_present((title, emp_type), " · ")
      let dates = norm_date(opt(exp, "date_range"))
      let loc = nz(opt(exp, "location"))
      block(width: 100%, {
        entry_head(company, dates, if role_line != "" { role_line } else { none }, loc)
        let bullets = items(exp, "bullets").filter(b => nz(b) != none)
        if bullets.len() > 0 {
          v(2pt)
          list(..bullets.map(b => [#str(b)]))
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
      let sub = nz(opt(proj, "subtitle_or_role"))
      let tech = nz(opt(proj, "tech_stack"))
      let dates = norm_date(opt(proj, "date_range"))
      let url = nz(opt(proj, "url"))
      let right_top = if dates != none { dates } else { tech }
      let sub_left = join_present((sub, if dates != none { tech } else { none }), " — ")
      block(width: 100%, {
        entry_head(
          pname,
          right_top,
          if sub_left != "" { sub_left } else { none },
          url,
        )
        let bullets = items(proj, "bullets").filter(b => nz(b) != none)
        if bullets.len() > 0 {
          v(2pt)
          list(..bullets.map(b => [#str(b)]))
        }
      })
      if i < projects.len() - 1 { v(if compact { 2.5pt } else { 4pt }) }
    }
  })
}

// --- Education ---
#let education = items(data, "education")
#if education.len() > 0 {
  section("Education", {
    for (i, edu) in education.enumerate() {
      let inst = nz(opt(edu, "institution"))
      let deg = nz(opt(edu, "degree_line"))
      let dates = norm_date(opt(edu, "date_range"))
      let loc = nz(opt(edu, "location"))
      let gpa = nz(opt(edu, "gpa"))
      let honors = nz(opt(edu, "honors_line"))
      let sub_right = join_present((if gpa != none { "GPA: " + gpa } else { none }, loc), "  ·  ")
      block(width: 100%, {
        entry_head(inst, dates, deg, if sub_right != "" { sub_right } else { none })
        if honors != none {
          v(1pt)
          text(size: 9.2pt, fill: rgb("#333333"))[#honors]
        }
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
      let code = nz(opt(cert, "credential_code"))
      let date_disp = nz(opt(cert, "date_display"))
      let left_part = join_present((cname, issuer, code), " — ")
      if left_part != "" {
        grid(
          columns: (1fr, auto),
          align: (left, right),
          [#left_part],
          if date_disp != none { text(size: 9pt, style: "italic")[#date_disp] } else { [] },
        )
      }
    }
  })
}

// --- Technical Skills ---
#let skills = items(data, "skills")
#if skills.len() > 0 {
  section("Technical Skills", {
    for cat in skills {
      let cname = nz(opt(cat, "category"))
      let line_str = nz(opt(cat, "items_line"))
      if line_str != none {
        if cname != none {
          text(weight: "bold")[#cname:]
          [ #line_str]
        } else {
          [#line_str]
        }
        linebreak()
      }
    }
  })
}

// --- Additional Optional Sections (Awards, Leadership/Volunteer, Publications, Languages) ---
#let extras = items(data, "extra_sections")
#for extra in extras {
  let sec_title = nz(opt(extra, "title"))
  let entries = items(extra, "entries")
  if sec_title != none and entries.len() > 0 {
    section(sec_title, {
      for (i, item) in entries.enumerate() {
        let etitle = nz(opt(item, "title"))
        let esub = nz(opt(item, "subtitle"))
        let edates = nz(opt(item, "date_range"))
        let eloc = nz(opt(item, "location"))
        block(width: 100%, {
          entry_head(etitle, edates, esub, eloc)
          let bullets = items(item, "bullets").filter(b => nz(b) != none)
          if bullets.len() > 0 {
            v(2pt)
            list(..bullets.map(b => [#str(b)]))
          }
        })
        if i < entries.len() - 1 { v(3pt) }
      }
    })
  }
}
