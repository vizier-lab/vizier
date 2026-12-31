#!/usr/bin/env bash
# Refuses a way around the hooks of plugins. A guard is only worth something if every tool call
# goes through it, so this pins the places that dispatch one and the one place that decides
# which hooks an agent has. The end-to-end half is the test over every kind of work in
# crates/vizier-core/tests/plugins_e2e.rs.
#
#   scripts/103-hook-gate-check.sh
#
# A new place that dispatches tool calls asks `before_tool` and `after_tool` around the call, and
# is then added to PLACES with how many it has.
set -euo pipefail

cd "$(dirname "$0")/.."

SRC=crates/vizier-core/src
# file | dispatches | questions before a call | questions after one
PLACES=(
  "$SRC/agents/agent/mod.rs|2|2|2"
  "$SRC/agents/tools/python/bridge.rs|2|1|1"
  # These are how a call gets from one of the above to its tool, and are reached no other way.
  "$SRC/agents/tools/mod.rs|1|0|0"
  "$SRC/agents/client/mod.rs|1|0|0"
  # A script's call on its way into the bridge.
  "$SRC/sandbox/runtime.rs|1|0|0"
)
# What a dispatch by name looks like, on one line or with the receiver on the line before.
DISPATCH='\.call\((&?(function_name|tool|tool_name|name|entry\.name)(\.clone\(\)|\.to_string\(\))?),'
BEFORE='gate\.before_tool\('
AFTER='self\.ctx\.gate\.after_tool\(|judged_result\(ctx,'

fail=0
error() {
  echo "::error::$1"
  fail=1
}

# A file without its tests: they come last, and may call what they like.
code() {
  awk '/^#\[cfg\(test\)\]/ { exit } !/^[[:space:]]*\/\// { print }' "$1"
}

count() {
  code "$1" | grep -cE "$2" || true
}

for place in "${PLACES[@]}"; do
  IFS='|' read -r file dispatches before after <<<"$place"
  for pair in "$DISPATCH=$dispatches=calls of tools" "$BEFORE=$before=questions before a call" "$AFTER=$after=questions after a call"; do
    what="${pair##*=}"
    rest="${pair%=*}"
    expected="${rest##*=}"
    pattern="${rest%=*}"
    found=$(count "$file" "$pattern")
    [ "$found" = "$expected" ] || error "$file has $found $what, and $expected are accounted for"
  done
done

while IFS= read -r file; do
  case "$file" in *tests.rs | */tests/*) continue ;; esac
  for place in "${PLACES[@]}"; do
    [ "$file" = "${place%%|*}" ] && continue 2
  done
  [ "$(count "$file" "$DISPATCH")" = 0 ] || error "$file calls a tool by name without asking the hooks"
done < <(find "$SRC" -name '*.rs' -type f | sort)

# Which hooks an agent has is decided in one place, and an open gate exists in tests only.
while IFS= read -r file; do
  case "$file" in *tests.rs | */tests/* | "$SRC/plugins/hooks.rs" | "$SRC/plugins/asks.rs") continue ;; esac
  [ "$(count "$file" 'hooks::Gate::(new|default)\(|gate: (Default::default|Gate::default)\(')" = 0 ] ||
    error "$file makes a gate of its own; take it from the tools the work goes on with"
done < <(grep -rlE 'Gate' "$SRC" --include='*.rs' | sort)
grep -B1 'pub fn open_for_tests' "$SRC/plugins/hooks.rs" | grep -q 'cfg(test)' ||
  error "a gate that lets everything pass must not exist outside tests"

[ "$fail" = 0 ] && echo "hook gate check: every tool call is asked about"
exit "$fail"
