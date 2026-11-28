// ResumeForge cover letter template (matching classic ATS style)

#let data = json("/cover_letter.json")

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

#set page(paper: "us-letter", margin: (x: 0.85in, y: 0.8in), numbering: none)
#set text(font: "Libertinus Serif", size: 10.5pt, fill: rgb("#111111"))
#set par(justify: false, leading: 0.65em, spacing: 1em)

#let accent = rgb("#1B4965")

#let basics = opt(data, "basics")
#if basics != none {
  let name = nz(opt(basics, "name"))
  if name != none {
    text(size: 18pt, weight: "bold")[#name]
    linebreak()
  }
  let contact = join_present(
    (
      nz(opt(basics, "location")),
      nz(opt(basics, "email")),
      nz(opt(basics, "phone")),
      nz(opt(basics, "linkedin")),
    ),
    "  |  ",
  )
  if contact != "" {
    text(size: 9.5pt, fill: rgb("#444444"))[#contact]
  }
  v(4pt)
  line(length: 100%, stroke: 0.6pt + accent)
}

#v(14pt)

#let date = nz(opt(data, "date"))
#if date != none {
  text(size: 10pt, fill: rgb("#444444"))[#date]
  v(8pt)
}

#let company = nz(opt(data, "company"))
#let role = nz(opt(data, "role"))
#if company != none or role != none {
  text(weight: "bold")[Re: #join_present((role, company), " at ")]
  v(10pt)
}

#let greeting = nz(opt(data, "greeting"))
#if greeting != none {
  [#greeting]
  v(6pt)
}

#for para in items(data, "paragraphs") {
  if nz(para) != none {
    [#para]
    parbreak()
  }
}

#let signoff = nz(opt(data, "signoff"))
#if signoff != none {
  v(6pt)
  [#signoff]
}
