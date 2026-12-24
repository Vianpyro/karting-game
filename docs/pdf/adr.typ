// typst compile --root . docs/pdf/adr.typ target/adr.pdf
#import "../template.typ": document
#show: document.with(title: "Architecture decision records")
#include "../adr/index.typ"
