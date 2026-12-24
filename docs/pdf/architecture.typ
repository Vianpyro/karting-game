// typst compile --root . docs/pdf/architecture.typ target/architecture.pdf
#import "../template.typ": document
#show: document.with(title: "Architecture")
#set heading(numbering: "1.1")
#include "../architecture.typ"
