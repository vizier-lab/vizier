set windows-shell := ["powershell.exe", "-NoLogo", "-NoProfile", "-Command"]

install:
  @cargo install cargo-watch
  @echo -e "\\e[1;34minstalling the public API checker (needs the nightly rustdoc)\\e[0m\n"
  rustup toolchain install nightly --profile minimal
  cargo install cargo-public-api --locked
  @echo -e "\\e[1;32minstalling core dependencies\\e[0m\n"
  cargo fetch
  @echo -e "\n\\e[1;32mDone\\e[0m"
  @echo -e "\n\\e[1;34minstalling webui dependencies\\e[0m\n"
  # landing/ and dummyplug/ are submodules; design/ and webui/ are plain folders of this repo.
  git submodule update --init --recursive
  cd design && npm i
  cd webui && npm i
  cd dummyplug && npm ci
  cd landing && VIZIER_SOURCE=.. node scripts/link-design.mjs && VIZIER_SOURCE=.. npm i
  @echo -e "\n\\e[1;32mDone\\e[0m"

# Check out a branch in the workspace and the same-named branch in each submodule, then pull.
# A branch that doesn't exist yet is created, from the current commit, in the workspace and in every submodule.
checkout branch:
  #!/usr/bin/env bash
  set -euo pipefail
  has_branch() {
    git show-ref --verify --quiet "refs/heads/{{branch}}" || git show-ref --verify --quiet "refs/remotes/origin/{{branch}}"
  }
  git fetch --all --prune
  if has_branch; then
    git checkout "{{branch}}"
    git pull --ff-only || echo "no upstream to pull for {{branch}}"
    git submodule update --init
  else
    git checkout -b "{{branch}}"
    echo -e "\e[1;32mcreated {{branch}}\e[0m"
  fi
  for sm in $(git submodule --quiet foreach 'echo $sm_path'); do
    (
      cd "$sm"
      git fetch --all --prune --quiet
      if has_branch; then
        git checkout "{{branch}}"
        git pull --ff-only || echo "$sm: no upstream to pull for {{branch}}"
        echo -e "\e[1;32m$sm -> {{branch}}\e[0m"
      else
        git checkout -b "{{branch}}"
        echo -e "\e[1;32m$sm -> {{branch}} (created)\e[0m"
      fi
    )
  done

run:
  @cargo run -- run --config dev.vizier.yaml

run-d:
  @cargo run -- run -d --config dev.vizier.yaml

shutdown:
  @cargo run -- shutdown --config dev.vizier.yaml

dev:
  cargo watch -s "just run"

# Jaeger all-in-one for local traces: UI on http://localhost:16686, OTLP on 4317 (gRPC) / 4318 (HTTP).
jaeger:
  @docker rm -f vizier-jaeger >/dev/null 2>&1 || true
  docker run -d --name vizier-jaeger -p 16686:16686 -p 4317:4317 -p 4318:4318 jaegertracing/jaeger:2.22.0
  @echo -e "\n\e[1;32mJaeger UI: http://localhost:16686\e[0m"

jaeger-down:
  @docker rm -f vizier-jaeger

# `just run` exporting traces to the local Jaeger (`just jaeger` first). Jaeger takes no
# metrics, so they're off here; point OTEL_EXPORTER_OTLP_ENDPOINT at a collector to get them.
# Prompts and replies are captured on the spans: fine locally, never in production.
run-otel:
  OTEL_EXPORTER_OTLP_ENDPOINT=http://localhost:4318 OTEL_METRICS_EXPORTER=none OTEL_INSTRUMENTATION_GENAI_CAPTURE_MESSAGE_CONTENT=true cargo run -- run --config dev.vizier.yaml

dev-otel:
  cargo watch -s "just run-otel"

docker:
  @docker-compose down && docker-compose up -d

build:
  @cd webui && npm run build

# The website (landing page, blog and docs) lives in the landing/ submodule and
# is built from the same docs/ and design/ sources as this checkout.
landing:
  @cd landing && VIZIER_SOURCE=.. npm run dev

landing-build:
  @cd landing && VIZIER_SOURCE=.. npm run build

landing-sync:
  @cd landing && VIZIER_SOURCE=.. npm run sync

release:
  @cargo build --release -p vizier

catalogue-update:
  python3 -I scripts/catalogue_update.py

# Branch and dirty state of the workspace and every submodule.
status:
  @git status -sb
  @git submodule foreach --quiet 'printf "\n\033[1;34m%s\033[0m\n" "$sm_path"; git status -sb'

# Pull the current branch of the workspace and every submodule (fast-forward only).
pull:
  git pull --ff-only
  git submodule foreach 'git pull --ff-only || true'

# Commit everything (git add -A) with <message> in each submodule that has changes, then in the workspace, which also records the new submodule pins.
# Repos with nothing to commit are skipped; a submodule on a detached HEAD aborts the run before anything is committed.
commit message:
  #!/usr/bin/env bash
  set -euo pipefail
  msg={{quote(message)}}
  mods=$(git submodule --quiet foreach 'echo $sm_path')
  for sm in $mods; do
    if [ -n "$(git -C "$sm" status --porcelain)" ] && ! git -C "$sm" symbolic-ref -q HEAD >/dev/null; then
      echo -e "\e[1;31m$sm has changes on a detached HEAD, check out a branch first\e[0m"
      exit 1
    fi
  done
  for sm in $mods; do
    if [ -n "$(git -C "$sm" status --porcelain)" ]; then
      git -C "$sm" add -A
      git -C "$sm" commit -q -m "$msg"
      echo -e "\e[1;32m$sm committed\e[0m"
    fi
  done
  git add -A
  if git diff --cached --quiet; then
    echo "workspace: nothing to commit"
  else
    git commit -q -m "$msg"
    echo -e "\e[1;32mworkspace committed\e[0m"
  fi

# Push the current branch of every submodule (landing, dummyplug), then the workspace, so pins never point at unpushed commits.
# A submodule on a detached HEAD is skipped.
push:
  #!/usr/bin/env bash
  set -euo pipefail
  for sm in $(git submodule --quiet foreach 'echo $sm_path'); do
    if git -C "$sm" symbolic-ref -q HEAD >/dev/null; then
      echo -e "\e[1;34m$sm\e[0m"
      git -C "$sm" push -u origin HEAD
    else
      echo -e "\e[1;33m$sm: detached HEAD, skipped\e[0m"
    fi
  done
  git push -u origin HEAD

# Install the commit-msg hook everywhere: `core.hooksPath` in the workspace and, as an absolute
# path, in every submodule. A submodule is a separate repository with no `.githooks/` of its own, so
# a relative path there points at nothing and the hook silently never runs.
# Ends with a self-test against the spec-kit commit messages, so a broken rule fails loudly here.
hooks:
  #!/usr/bin/env bash
  set -euo pipefail
  hookdir="$(pwd)/.githooks"
  if [ ! -x "$hookdir/commit-msg" ]; then
    echo -e "\033[1;31m$hookdir/commit-msg is missing or not executable\033[0m"
    exit 1
  fi
  git config core.hooksPath .githooks
  echo -e "\033[1;32mworkspace: core.hooksPath -> .githooks\033[0m"
  mods=$(git submodule --quiet foreach 'echo $sm_path')
  for sm in $mods; do
    git -C "$sm" config core.hooksPath "$hookdir"
    echo -e "\033[1;32m$sm: core.hooksPath -> $hookdir\033[0m"
  done

  # Self-test. Valid: the seven `docs:` messages of the spec-kit config, one `feat:`, one `chore:`,
  # and a breaking change. Invalid: the old `doc:` type, a free-form subject, a `[Spec Kit]` prefix.
  cfg=.specify/extensions/git/git-config.yml
  messages=$(sed -n 's/^[[:space:]]*[a-z_]*message: "\(.*\)"$/\1/p' "$cfg")
  docs_msgs=$(printf '%s\n' "$messages" | grep '^docs:' || true)
  n_docs=$(printf '%s\n' "$docs_msgs" | grep -c . || true)
  if [ "$n_docs" -ne 7 ]; then
    echo -e "\033[1;31mexpected 7 docs: messages in $cfg, found $n_docs\033[0m"
    exit 1
  fi
  tmp=$(mktemp)
  trap 'rm -f "$tmp"' EXIT
  accepted=0
  rejected=0
  failed=0
  accept() {
    printf '%s\n' "$1" > "$tmp"
    if sh .githooks/commit-msg "$tmp"; then
      accepted=$((accepted + 1))
    else
      echo -e "\033[1;31mrejected a valid message: $1\033[0m"
      failed=$((failed + 1))
    fi
  }
  reject() {
    printf '%s\n' "$1" > "$tmp"
    if sh .githooks/commit-msg "$tmp" 2>/dev/null; then
      echo -e "\033[1;31maccepted an invalid message: $1\033[0m"
      failed=$((failed + 1))
    else
      rejected=$((rejected + 1))
    fi
  }
  while IFS= read -r m; do
    if [ -n "$m" ]; then accept "$m"; fi
  done <<< "$docs_msgs"
  feat_msg=$(printf '%s\n' "$messages" | grep '^feat:' | head -n 1 || true)
  chore_msg=$(printf '%s\n' "$messages" | grep '^chore:' | head -n 1 || true)
  if [ -n "$feat_msg" ]; then accept "$feat_msg"; fi
  if [ -n "$chore_msg" ]; then accept "$chore_msg"; fi
  accept 'feat(bedrock-sso)!: add credential source'
  reject 'doc: add tasks'
  reject 'update files'
  reject '[Spec Kit] add specification'

  echo -e "\n\033[1;34mcore.hooksPath\033[0m"
  printf '  %-10s %s\n' workspace "$(git config --get core.hooksPath || echo '(unset)')"
  for sm in $mods; do
    printf '  %-10s %s\n' "$sm" "$(git -C "$sm" config --get core.hooksPath || echo '(unset)')"
  done
  printf '\n  self-test: %s valid accepted, %s invalid rejected, %s failed\n' "$accepted" "$rejected" "$failed"
  if [ "$failed" -ne 0 ]; then
    echo -e "\033[1;31m$failed hook self-test failure(s)\033[0m"
    exit 1
  fi
  echo -e "\n\033[1;32mcommit-msg hook installed and self-tested\033[0m"

# Delete <branch> in the workspace and every submodule that has it.
# Safe by default: only merged branches, local only. Flags: --force (delete unmerged too), --remote (also delete it on origin).
branch-rm branch *flags:
  #!/usr/bin/env bash
  set -euo pipefail
  del=-d; remote=0
  for f in {{flags}}; do
    case "$f" in
      --force) del=-D ;;
      --remote) remote=1 ;;
      *) echo "unknown flag $f (use --force, --remote)"; exit 1 ;;
    esac
  done
  for repo in . $(git submodule --quiet foreach 'echo $sm_path'); do
    (
      cd "$repo"
      if git show-ref --verify --quiet "refs/heads/{{branch}}"; then
        git branch $del "{{branch}}" && echo "$repo: deleted local {{branch}}" || echo -e "\e[1;33m$repo: kept {{branch}} (checked out, or unmerged: use --force)\e[0m"
      fi
      if [ "$remote" = 1 ] && git ls-remote --exit-code --heads origin "{{branch}}" >/dev/null 2>&1; then
        git push origin --delete "{{branch}}" && echo "$repo: deleted origin/{{branch}}"
      fi
    )
  done

# A sibling worktree ../vizier-<branch> (slashes become dashes) on <branch>, created if missing, with submodules on the same branch.
# Dependencies are not shared: run `just install` there (or `npm i` in the pieces you touch).
worktree branch:
  #!/usr/bin/env bash
  set -euo pipefail
  dir="../vizier-$(echo "{{branch}}" | tr '/' '-')"
  git fetch --all --prune
  if git show-ref --verify --quiet "refs/heads/{{branch}}" || git show-ref --verify --quiet "refs/remotes/origin/{{branch}}"; then
    git worktree add "$dir" "{{branch}}"
  else
    git worktree add -b "{{branch}}" "$dir"
  fi
  git -C "$dir" submodule update --init
  (cd "$dir" && just checkout "{{branch}}")
  echo -e "\n\e[1;32mworktree ready: $(cd "$dir" && pwd)\e[0m"

# Every worktree of this repository.
worktrees:
  @git worktree list

# Remove the worktree made by `just worktree <branch>`. Refuses while it or its submodules have uncommitted changes; the branch is kept.
worktree-rm branch:
  #!/usr/bin/env bash
  set -euo pipefail
  dir="../vizier-$(echo "{{branch}}" | tr '/' '-')"
  [ -d "$dir" ] || { echo "no worktree at $dir"; exit 1; }
  if [ -n "$(git -C "$dir" status --porcelain)" ] || [ -n "$(git -C "$dir" submodule foreach --quiet --recursive 'git status --porcelain')" ]; then
    echo -e "\e[1;31m$dir has uncommitted changes, not removing\e[0m"
    exit 1
  fi
  # git refuses to remove a worktree that has submodules without --force; it is clean, so that is safe
  git worktree remove --force "$dir"
  git worktree prune
  echo "removed $dir (branch {{branch}} kept)"

test-focus package filter:
  cargo test -p '{{package}}' '{{filter}}'

test:
  cargo test --workspace

lint:
  cargo clippy --workspace

typecheck:
  cd design && npm run typecheck
  cd webui && npm run typecheck

# The WebUI and design checks the CI `web` job runs: typecheck and vitest, plus the token lints,
# which only report (both packages carry raw values on master).
web-check: typecheck
  -cd design && npm run lint:tokens
  -cd webui && npm run lint:tokens
  cd webui && npm test
  node --test scripts/*.test.mjs

# Pre-PR gate: clippy, cargo tests and the WebUI and design checks.
check: lint test web-check

# Regenerate webui/app/api/schema.d.ts from a running server (default http://localhost:9999, override with VIZIER_URL).
openapi:
  node scripts/openapi.mjs

# Rewrite crates/vizier-http/api.lock.json after an API change. It refuses unless API_VERSION
# was bumped as the change needs (minor for an addition; nothing may break within a major).
api-lock:
  VIZIER_WRITE_API_LOCK=1 cargo test -p vizier-http --test api_lock

test-scripts:
  node --test scripts/*.test.mjs

# Optional standalone model server. `just run` never starts this service.
dummyplug:
  npm --prefix dummyplug start

dummyplug-test:
  npm --prefix dummyplug test

# Everything the desktop app (app/) needs to build: the system libraries Tauri links against
# (Linux: webkit2gtk and friends through apt; macOS needs only the Xcode command line tools),
# the Tauri CLI, and the app workspace's crates.
# Regenerate the stable public API listing of vizier-core after a change to it.
[unix]
public-api:
  cargo public-api -p vizier-core --omit blanket-impls > crates/vizier-core/public-api.txt

[unix]
install-app:
  #!/usr/bin/env bash
  set -euo pipefail
  echo -e "\n\e[1;34minstalling desktop app dependencies\e[0m\n"
  case "$(uname -s)" in
    Linux)
      if command -v apt-get >/dev/null 2>&1; then
        pkgs="libgtk-3-dev libgtk-4-dev librsvg2-dev patchelf libssl-dev build-essential cmake ninja-build curl wget file libnss3-dev libatk-bridge2.0-dev libxkbcommon-dev libgbm-dev libasound2-dev libclang-dev libpipewire-0.3-dev"
        missing=""
        for p in $pkgs; do dpkg -s "$p" >/dev/null 2>&1 || missing="$missing $p"; done
        if [ -n "$missing" ]; then
          echo "installing system packages:$missing"
          sudo apt-get update
          sudo apt-get install -y $missing
        fi
      else
        echo "no apt-get here: install gtk3, gtk4, librsvg2, patchelf, cmake, ninja, nss, atk-bridge, xkbcommon, gbm, alsa, libclang and pipewire with your package manager"
      fi
      ;;
    Darwin)
      xcode-select -p >/dev/null 2>&1 || xcode-select --install || true
      # CEF's wrapper library is built with CMake and Ninja.
      for tool in cmake ninja; do command -v "$tool" >/dev/null 2>&1 || brew install "$tool"; done
      ;;
  esac
  # Tauri 3's CLI bundles Chromium (CEF) and its helpers; the app starts only from that bundle.
  [ "$(cargo tauri --version 2>/dev/null)" = "tauri-cli 3.0.0-alpha.6" ] || cargo install tauri-cli --version '=3.0.0-alpha.6' --locked
  (cd app && cargo fetch)
  echo -e "\n\e[1;32mDone\e[0m"

# Windows: the app's project dependencies only. The system prerequisites (MSVC Build Tools, CMake,
# Ninja, LLVM) are installed by hand, see the README.
[windows]
install-app:
  if ((cargo tauri --version 2>$null) -ne "tauri-cli 3.0.0-alpha.6") { cargo install tauri-cli --version '=3.0.0-alpha.6' --locked }
  cd app; cargo fetch
  powershell.exe -NoProfile -ExecutionPolicy Bypass -File scripts/onnxruntime-dll.ps1
  cd design; npm ci
  cd webui; npm ci

[working-directory: 'app']
app-dev:
  cargo tauri dev

app-build:
  npm --prefix webui run build
  cd app; cargo tauri build

[working-directory: 'app']
app-test:
  cargo test

# Build the desktop app as a standalone binary with the WebUI compiled in: no Vite dev server and
# no file watcher, so nothing restarts under you. Start it with `just app-run`.
app-debug:
  npm --prefix webui run build
  cd app; cargo tauri build --debug --config '{"bundle":{"createUpdaterArtifacts":false}}' {{ if os() == "macos" { "--bundles app" } else { "--no-bundle" } }}

# Run the binary `just app-debug` produced. Run `just app-debug` again to see new code.
# On macOS Chromium loads only from inside the .app bundle.
[unix]
app-run:
  {{ if os() == "macos" { "app/target/debug/bundle/macos/Vizier.app/Contents/MacOS/vizier-app" } else { "app/target/debug/vizier-app" } }}

[windows]
app-run:
  app\target\debug\vizier-app.exe
