// Shared layout. Content documents import the helpers; only the entry points in
// pdf/ apply `document`.

// The two documents are compiled separately, so a reference is a link only when
// its target is in the current document.
#let _xref(dest, body) = context {
  if query(dest).len() > 0 { link(dest, body) } else { body }
}
#let adr(n, body: none) = _xref(label("adr-" + n), if body == none { "ADR-" + n } else { body })
#let arch(name, body) = _xref(label("arch-" + name), body)

#let validation(id, body) = block(fill: luma(245), inset: 10pt, radius: 3pt, width: 100%)[
  *Validation #id.* #body
]

#let document(title: "", body) = {
  set std.document(title: title)
  set page(paper: "a4", margin: 2.2cm, numbering: "1")
  set text(size: 10.5pt, lang: "en")
  set par(justify: true)
  show link: set text(fill: rgb("#0b57a4"))
  show raw.where(block: true): block.with(fill: luma(248), inset: 8pt, radius: 3pt, width: 100%)
  show table: set par(justify: false)
  align(center, text(size: 20pt, weight: "bold", title))
  v(1em)
  outline(depth: 2)
  pagebreak()
  body
}
