#!/usr/bin/env bash
# Guards three structure rules of CLAUDE.md:
#   1. Backend crates do not depend on ncrs-ui-kit.
#   2. No Rust file over 1000 lines.
#   3. No fixed line between areas: outside the kit a line is a splitter handle.
# It also checks that strings.json is valid JSON.
# The allowances below are the current exceptions. They may only shrink.
set -euo pipefail
cd "$(dirname "$0")/.."

backend_crates="ncrs-fs ncrs-index ncrs-index-types ncrs-intake ncrs-pipeline ncrs-ai ncrs-filing ncrs-config ncrs-jobs ncrs-ocr-vision ncrs-priority ncrs-sandbox ncrs-console ncrs-user-verify ncrs-os-probe ncrs-space ncrs-mail"
kit_allowance="ncrs-filing"

oversized_allowance="
src/ui_tests/mod.rs
src/e2e_tests/mod.rs
crates/ncrs-index/src/index/mod.rs
crates/ncrs-index/src/documents/mod.rs
crates/ncrs-pipeline/src/runner/mod.rs
crates/ncrs-intake/src/filing_plan/tests/mod.rs
crates/ncrs-index/src/model/mod.rs
"

# Lines that are not between areas: under column titles, the edge of a window
# bar, two columns of a dialog, a quoted mail, and the two mail panels side by
# side, which only the snapshots draw (in the app they lie in the file panels).
rule_allowance="
crates/ncrs-git-view/src/view/commits.rs
crates/ncrs-mail-view/src/compose/view.rs
crates/ncrs-mail-view/src/view/mod.rs
crates/ncrs-palette/src/command_line/view.rs
crates/ncrs-settings/src/trial_ended.rs
src/ui/statusbar/mod.rs
src/ui/titlebar.rs
"

status=0

# build.rs reads strings.json line by line and lets a broken line pass;
# every other reader of the file does not.
if ! command -v jq >/dev/null 2>&1; then
  echo "::error::jq is not installed; it is needed to check that strings.json is valid JSON"
  status=1
elif ! jq empty strings.json; then
  echo "::error file=strings.json::strings.json is not valid JSON; fix the syntax error reported by jq above"
  status=1
fi

for crate in $backend_crates; do
  case " $kit_allowance " in *" $crate "*) continue ;; esac
  # Only the [dependencies] and [build-dependencies] tables, not dev-dependencies.
  if awk '/^\[/ { in_deps = ($0 == "[dependencies]" || $0 == "[build-dependencies]") }
          in_deps && /^ncrs-ui-kit[ =]/ { found = 1 }
          END { exit !found }' "crates/$crate/Cargo.toml"; then
    echo "::error file=crates/$crate/Cargo.toml::backend crate $crate depends on ncrs-ui-kit"
    status=1
  fi
done

while IFS= read -r file; do
  lines=$(wc -l < "$file")
  if [[ "$lines" -gt 1000 ]] && ! printf '%s\n' "$oversized_allowance" | grep -qxF "$file"; then
    echo "::error file=$file::$file has $lines lines; split it (limit about 1000)"
    status=1
  fi
done < <(git ls-files 'src/*.rs' 'crates/*.rs')

while IFS= read -r file; do
  if ! printf '%s\n' "$rule_allowance" | grep -qxF "$file"; then
    echo "::error file=$file::$file draws a fixed line; between areas use splitter::handle, under a head use distance"
    status=1
  fi
done < <(git grep -lE '(vertical|horizontal)_rule\(' -- 'src/*.rs' 'crates/*.rs' ':!crates/ncrs-ui-kit/')

exit $status
