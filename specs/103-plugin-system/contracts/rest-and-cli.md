# Contract: plugins over REST, gRPC and the command line

Every route has a gRPC operation calling the same `service::plugins` function. All need `settings:plugins` and a person, except where noted.

| Route | Does |
|---|---|
| `GET /plugins` | installed ones: version, state, what they add, what needs them |
| `GET /plugins/{id}` | one, with settings, versions, needs, limits, nodes |
| `PUT /plugins/{id}` | on or off, settings, limits, modes of WebUI items |
| `DELETE /plugins/{id}` | remove |
| `POST /plugins/{id}/restart`, `/check-update`, `/go-back` | |
| `GET /plugins/{id}/output?after=` | recent output, secrets taken out |
| `GET /plugins/{id}/events?before=` | what its hooks did |
| `POST /plugins/installs` | `{source}` or `{update: id}`; starts fetching. An archive is uploaded first, as any file |
| `GET /plugins/installs/{id}` | state, and the review once there is one |
| `POST /plugins/installs/{id}/approve` | `{fingerprint, settings, limits}` |
| `POST /plugins/installs/{id}/check` | looks for the requirements again |
| `POST /plugins/installs/{id}/cancel`, `/retry` | |
| `GET /plugins/installs/{id}/output?after=` | build output from an offset |
| `GET`, `PUT /plugins/hooks` | the order at each point |
| `GET /plugins/webui` | *any signed-in person*: pages, widgets, overlays, actions and looks they may use |
| `PUT /plugins/widgets/{plugin}/{widget}` | *any signed-in person*: their own placement |
| `POST /plugins/{id}/surfaces/{surface}/ticket` | *any signed-in person who may see it*: the frame's address |
| `POST /plugins/{id}/call`, `/actions/{action}` | the same: a page or an action calls its plugin |
| `GET /plugins/brand` | *public*: the default look and sign-in brand, or nothing |

Turning off, removing, updating and going back answer `409 needs_confirming` with what would happen; the same request with `confirm: <token from that answer>` does it. If the facts changed meanwhile the token no longer fits and a new answer comes.

```json
{ "code": "needs_confirming", "confirm": "…", "agents": 14,
  "lifts_policy": true, "turns_off": ["ticket_alerts"], "goes_on_without": ["ticket_desk"] }
```

Other refusals: `409 id_taken`, `409 changed_since_review`, `409 plugin_missing {needs}`, `409 version_conflict {plugin, wanted_by}`, `409 circle {plugins}`, `422 manifest {field, expected}`, `422 unsafe_package`, `422 credentials_in_url`, `403 builds_not_allowed`.

## The review

```json
{ "fingerprint": "sha256…", "commit": "9f3c…", "manifest": { … }, "readme": "…",
  "programs": [{ "name": "Git LFS", "state": "missing", "optional": false, "install": "…" }],
  "plugins":  [{ "id": "harbour_directory", "state": "missing", "wanted": ">=1.2", "source": {…} }],
  "commands": [["sh", "./install.sh"]],
  "scripts":  [{ "path": "install.sh", "text": "…", "downloads": [5] }],
  "warnings": ["low_contrast"], "blocked_by": ["programs", "plugins"],
  "changes":  { … } }
```
`changes` is there for an update: what differs from the installed version, new permissions first.

## Command line

```text
vizier plugin list
vizier plugin install <url|folder|archive> [--ref v1.4.0] [--subfolder x] [--link] [--yes]
vizier plugin update <id> [--yes]      vizier plugin back <id>
vizier plugin on|off|remove <id>       vizier plugin logs <id>
vizier run --no-plugins
```

They use the command socket of a running Vizier. `off` and `list` also work when it isn't running, on the storage itself. `install` prints the same review and asks; `--yes` answers for a script, and still refuses what the review would block. The person recorded is "the server's command line".

## Configuration

```yaml
plugins:
  enabled: true
  allow_builds: true
```
