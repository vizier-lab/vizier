# Contract: the file and the command line

## Vizierfile exported by itself

```yaml
requires:
  integrations:
    - name: github
      kind: mcp
      family: mcp
      needed: true
      enabled: true
      settings: {}
      needs: [command]
```

No setting's value, and no name a person typed inside one (`env.*`, `headers.*`).

## Vizierfile inside a `.vz`

With settings: as before this feature. Without: as above.

## `vizier agent export`

No flag changes. It takes every connection, and all or none of the schedules and triggers.

- With parts: a `.vz` with settings, as today.
- `--no-parts`: a Vizierfile, now without connection settings. The help text says so.
- `--unpacked` with `--no-parts`: the folder's Vizierfile also has none.

## `vizier agent import`

`--integration NAME.PATH=VALUE` accepts any field of the connection's kind, not only keys:

```sh
vizier agent import Aria.Vizierfile \
  --integration github.command=npx \
  --integration 'github.args=["-y","@modelcontextprotocol/server-github"]' \
  --integration github.env.GITHUB_TOKEN=env:GITHUB_TOKEN
```

- Lists, numbers and switches are JSON; text is taken as it is.
- A value of the wrong type, or a field the kind doesn't have, is refused by name.
- `--dry-run` lists every missing field.
