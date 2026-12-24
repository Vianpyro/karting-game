#!/usr/bin/env bash
# Checks the form of the ADRs, and that an accepted one keeps its text. Between BASE and HEAD only
# its status may change. A deliberate edit is explained by an "ADR-edit: <reason>" commit trailer.
# From the repository root: bash tests/policy/adr.sh [BASE]
set -euo pipefail

base=${1:-}
failed=0
fail() { echo "FAIL  $1"; failed=1; }

for file in docs/adr/[0-9]*.typ; do
  name=$(basename "$file")
  number=${name%%-*}
  grep -q "^== ADR-$number: .* <adr-$number>\$" "$file" || fail "$name: title or label"
  grep -q '^\*Status:\* ' "$file" || fail "$name: no status"
  for section in Context 'Options considered' Decision Consequences; do
    grep -qx "=== $section" "$file" || fail "$name: no section $section"
  done
  grep -qF "#include \"$name\"" docs/adr/index.typ || fail "$name: not included in the index"
  grep -qF "[#adr(\"$number\", body: \"$number\")]," docs/adr/index.typ || fail "$name: not in the table"
done

if [ -n "$base" ] && git cat-file -e "$base^{commit}" 2>/dev/null; then
  reason=$(git log --format=%B "$base..HEAD" | sed -n 's/^ADR-edit: *\(..*\)$/\1/p' | head -n 1)
  text() { grep -vE '^\*Status:\*|^#import ' || true; }
  while read -r file; do
    old=$(git show "$base:$file" 2>/dev/null) || continue
    grep -qi '^\*Status:\* *accepted' <<<"$old" || continue
    [ -e "$file" ] && [ "$(text <<<"$old")" = "$(text <"$file")" ] && continue
    [ -n "$reason" ] || fail "$file changed after acceptance: write a new ADR, or an ADR-edit trailer"
  done < <(git diff --name-only "$base" HEAD -- 'docs/adr/[0-9]*.typ')
fi

[ "$failed" -eq 0 ] && echo "ok    ADRs"
exit "$failed"
