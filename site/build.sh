#!/usr/bin/env bash
# Builds each document as PDF and HTML into _site. From the repository root: bash site/build.sh
set -euo pipefail

out=_site
rm -rf "$out"
mkdir -p "$out"
cp site/index.html site/style.css "$out/"
for slug in adr architecture; do
  typst compile --root . "docs/pdf/$slug.typ" "$out/$slug.pdf"
  typst compile --root . --features html --format html "docs/pdf/$slug.typ" "$out/$slug.html"
done

# A mistyped label still compiles, into a link that leads nowhere.
site=https://vianpyro.github.io/karting-game/
failed=0
for page in adr architecture; do
  while read -r target; do
    file=$page.html
    case $target in "$site"*) file=${target#"$site"} file=${file%%#*} ;; esac
    grep -qF "id=\"${target#*#}\"" "$out/$file" || { echo "dead link in $page: $target"; failed=1; }
  done < <(grep -oE "href=\"(${site}[a-z]+\.html)?#[^\"]+\"" "$out/$page.html" | sed 's/^href="//; s/"$//' | sort -u)
done
[ "$failed" -eq 0 ] && echo "ok    links"
exit "$failed"
