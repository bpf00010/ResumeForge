// ResumeForge cover letter template (display-only RenderCoverLetter JSON)

#let data = json("/cover_letter.json")

#let opt(d, k) = if type(d) == dictionary and k in d { d.at(k) } else { none }
#let nz(s) = if s == none or type(s) != str or s == "" { none } else { str(s) }
#let items(d, k) = {
  let v = opt(d, k)
  if v != none and type(v) == array { v } else { () }
}

#set page(paper: "us-letter", margin: (x: 0.85in, y: 0.8in), numbering: none)
#set text(font: "Libertinus Serif", size: 10.5pt, fill: rgb("#111111"))
#set par(justify: false, leading: 0.65em, spacing: 1em)

#let accent = rgb("#1B4965")

#let full_name = nz(opt(data, "full_name"))
#if full_name != none {
  text(size: 18pt, weight: "bold")[#full_name]
  linebreak()
}
#let contact_line = nz(opt(data, "contact_line"))
#if contact_line != none {
  text(size: 9.5pt, fill: rgb("#444444"))[#contact_line]
}
#if full_name != none or contact_line != none {
  v(4pt)
  line(length: 100%, stroke: 0.6pt + accent)
}

#v(14pt)

#let date = nz(opt(data, "date"))
#if date != none {
  text(size: 10pt, fill: rgb("#444444"))[#date]
  v(8pt)
}

#let subject = nz(opt(data, "subject_line"))
#if subject != none {
  text(weight: "bold")[#subject]
  v(10pt)
}

#let greeting = nz(opt(data, "greeting"))
#if greeting != none {
  [#greeting]
  v(6pt)
}

#for para in items(data, "paragraphs") {
  let p = nz(para)
  if p != none {
    [#str(p)]
    parbreak()
  }
}

#let signoff = nz(opt(data, "signoff"))
#if signoff != none {
  v(6pt)
  [#signoff]
}
