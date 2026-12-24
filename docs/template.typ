// Shared layout. Content documents import the helpers; only the entry points in
// pdf/ apply `document`.

#let site = "https://vianpyro.github.io/karting-game/"

// The two documents are compiled separately, so a reference to the other one
// leads to the published site.
#let _xref(dest, slug, body) = context {
  if query(dest).len() > 0 { link(dest, body) } else { link(site + slug + ".html#" + str(dest), body) }
}
#let adr(n, body: none) = _xref(label("adr-" + n), "adr", if body == none { "ADR-" + n } else { body })
#let arch(name, body) = _xref(label("arch-" + name), "architecture", body)

#let validation(id, body) = context {
  if target() == "html" {
    html.elem("div", attrs: (class: "validation"))[*Validation #id.* #body]
  } else {
    block(fill: luma(245), inset: 10pt, radius: 3pt, width: 100%)[*Validation #id.* #body]
  }
}

#let document(title: "", slug: "", body) = {
  set std.document(title: title)
  set text(size: 10.5pt, lang: "en")
  context if target() == "html" {
    html.elem("link", attrs: (rel: "stylesheet", href: "style.css"))
    html.elem("nav")[#link("index.html")[Documentation] #link(slug + ".pdf")[PDF version]]
    heading(level: 1, numbering: none, outlined: false, title)
    outline(depth: 2)
    body
  } else {
    set page(paper: "a4", margin: 2.2cm, numbering: "1")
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
}
