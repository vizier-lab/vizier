#!/bin/bash
# Translate container env vars to `vizier run` CLI flags, then exec the binary
# so signals (SIGTERM, SIGINT) propagate correctly to the foreground process.
#
# Resolution order for the workspace:
#   1. VIZIER_DATA_DIR or VIZIER_WORKSPACE (env var)
#   2. $HOME/.vizier (default; the image links it to /data)
#
# For subcommands other than `run` (e.g. `shutdown`, `agent ps`), env-var
# translation is skipped and args are passed through to `vizier` directly.
set -euo pipefail

SUBCOMMAND="${1:-run}"

if [ "$SUBCOMMAND" != "run" ]; then
  exec vizier "$@"
fi

# Env vars act as defaults; explicit user args appended LAST so they win via
# clap's last-wins behavior. data-dir wins over workspace if both are set
# (matches CLI precedence).
DATA_DIR="${VIZIER_DATA_DIR:-${VIZIER_WORKSPACE:-}}"

# The secret that signs login tokens must be known only to this server, so
# without VIZIER_JWT_SECRET one is generated and kept in the workspace, where
# the next start (or a recreated container on the same volume) finds it.
# Prints the secret; everything said to the person goes to stderr.
workspace_jwt_secret() {
  local dir file secret tmp
  if [ -n "$DATA_DIR" ]; then
    dir="$DATA_DIR"
  elif [ -n "${VIZIER_CONFIG:-}" ]; then
    dir="$(dirname "$VIZIER_CONFIG")/.vizier"
  else
    dir="$HOME/.vizier"
  fi
  file="$dir/.runtime/jwt.key"

  if [ -s "$file" ]; then
    # An unreadable file stops the start: replacing it would sign everyone out.
    cat "$file"
    return
  fi

  secret="$(head -c 32 /dev/urandom | od -An -v -tx1 | tr -d ' \n')"
  [ "${#secret}" -eq 64 ] || { echo "vizier: could not generate a JWT secret" >&2; return 1; }

  # Written beside the final name and moved, so a stopped start leaves no half a key.
  tmp="$file.$$"
  if (umask 077 && mkdir -p "$dir/.runtime" && printf '%s' "$secret" > "$tmp" && mv "$tmp" "$file") 2>/dev/null; then
    echo "vizier: VIZIER_JWT_SECRET is not set; generated one in $file" >&2
  else
    echo "vizier: VIZIER_JWT_SECRET is not set and $file cannot be written; people have to sign in again after a restart" >&2
  fi
  printf '%s' "$secret"
}

if [ -z "${VIZIER_JWT_SECRET:-}" ]; then
  # Assigned before exporting: `export X=$(…)` would hide a failure from set -e.
  VIZIER_JWT_SECRET="$(workspace_jwt_secret)"
fi
export VIZIER_JWT_SECRET

args=(run)
[ -n "${VIZIER_CONFIG:-}" ]          && args+=(-c "$VIZIER_CONFIG")
[ -n "$DATA_DIR" ]                   && args+=(--data-dir "$DATA_DIR")
[ -n "${VIZIER_PORT:-}" ]            && args+=(--port "$VIZIER_PORT")
[ -n "${VIZIER_STORAGE:-}" ]         && args+=(--storage "$VIZIER_STORAGE")
[ -n "${VIZIER_OBJECTS:-}" ]         && args+=(--objects "$VIZIER_OBJECTS")
[ -n "${VIZIER_ROLE:-}" ]            && args+=(--role "$VIZIER_ROLE")
[ -n "${VIZIER_WORKERS:-}" ]         && args+=(--workers "$VIZIER_WORKERS")
[ -n "${VIZIER_WS_IDLE_TIMEOUT:-}" ] && args+=(--ws-idle-timeout "$VIZIER_WS_IDLE_TIMEOUT")
[ -n "${VIZIER_SHUTDOWN_GRACE:-}" ]  && args+=(--shutdown-grace "$VIZIER_SHUTDOWN_GRACE")
[ -n "${VIZIER_CATALOGUE_REFRESH:-}" ] && args+=(--catalogue-refresh "$VIZIER_CATALOGUE_REFRESH")
[ -n "${VIZIER_CATALOGUE_TTL:-}" ]     && args+=(--catalogue-ttl "$VIZIER_CATALOGUE_TTL")
[ -n "${VIZIER_BASE_URL:-}" ]        && args+=(--base-url "$VIZIER_BASE_URL")
[ -n "${VIZIER_MAX_UPLOAD_MB:-}" ]   && args+=(--max-upload-mb "$VIZIER_MAX_UPLOAD_MB")
[ -n "${VIZIER_EXTRA_ARGS:-}" ]      && args+=($VIZIER_EXTRA_ARGS)

# Append explicit user args (everything after "run", if any).
# Guarded: `${@:2}` is empty when $# is 0 or 1, but checking avoids any
# "set -e" issues on edge cases across bash versions.
if [ "$#" -ge 2 ]; then
  args+=("${@:2}")
fi

exec vizier "${args[@]}"
