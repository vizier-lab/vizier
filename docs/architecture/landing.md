# Website (landing/)

## Website (`landing/`)

The website is the submodule `vizier-lab/landing`, an Astro 7 + Starlight site served at `www.vizier.rs`. It owns three surfaces: the landing page at `/`, the blog at `/blog`, and the documentation at `/docs`. It is not part of the Rust binary or `cargo package`; `build.rs` never touches it.

**Sources stay in this repo.** `docs/src/` is the only docs source; `scripts/sync-vizier.mjs` copies it into the Starlight collection at build time, adds frontmatter (title, edit link), strips the source H1, rewrites relative `.md` links to `/docs/.../`, turns GitHub alert markers into labelled blockquotes, and generates the sidebar from `docs/src/SUMMARY.md`. Links to files outside the docs tree (the illustrative memory links) and code-fenced links are left alone. Blog posts are authored in `landing/src/content/blog/`, not here.

**The design system is shared, not copied.** `landing/package.json` consumes `@vizier/design` as `file:./design`; `landing/scripts/link-design.mjs` creates `landing/design` as a symlink to this checkout's `design/` (the deploy workflow points it at `.vizier-source/design`). There is one design pin, on this repo. The landing build imports `@vizier/design/styles.css` and components exactly like the WebUI; only interactive pieces hydrate. The landing repo cannot build without a vizier checkout, which is already true for docs.

**Deploy.** Push to `landing` master deploys that repo's Pages site. A vizier release dispatches `repository_dispatch` type `vizier-release` to `vizier-lab/landing` with `{version, ref}` (the release tag), so the site shows that version and its docs. `vizier` needs the `LANDING_DISPATCH_TOKEN` secret (fine-grained PAT, `landing`, Contents read/write). `SITE_URL` and `BASE_PATH` come from `actions/configure-pages`, so the same build works at `vizier-lab.github.io/landing/` and `www.vizier.rs`. The deploy workflow is `.github/workflows/deploy.yml` in the landing repo. `book.vizier.rs` stays on this repo's Pages: `.github/workflows/deploy-docs-redirect.yml` replaces the old mdBook artifact with a redirect to `/docs` (run it by hand at cutover). See `landing/README.md`.

**The catalogue ships with the site.** `design/` has no Pages site of its own: every landing deploy builds `storybook-static/` from the vizier checkout's `design/` (`.vizier-source/design`, at the dispatched `ref`, master by default) and copies it to `dist/design/`, published at `www.vizier.rs/design`. A push to vizier master that touches `design/` or `docs/` dispatches that deploy from `.github/workflows/deploy-landing.yml`. Because the catalogue is built inside the site deploy, a story that fails to build fails the website deploy rather than publishing half a site (and the CI `web` job builds the Storybook on every PR that touches `design/`, so it fails there first).

<!-- SPECKIT START -->
For additional context about technologies to be used, project structure,
shell commands, and other important information for the current feature, read
`specs/072-agent-apps/plan.md`.
<!-- SPECKIT END -->
