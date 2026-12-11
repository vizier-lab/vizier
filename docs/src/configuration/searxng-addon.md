# SearXNG addon

The **SearXNG** addon lets an agent search the web and the news through a [SearXNG](https://docs.searxng.org/) instance: a metasearch engine you host yourself (or one you trust) that asks several search engines at once and sends no API key to any of them. Add it on the agent's **Addons** page (agent menu → Connections).

It gives the agent two tools, listed under the `searxng` category:

| Tool | Searches |
|---|---|
| `searxng_search_web` | SearXNG's `general` category |
| `searxng_search_news` | SearXNG's `news` category |

Each takes a `query`, an optional `page` (from 1) and an optional `time_range` (`day`, `week`, `month` or `year`). A result has a title, an address, a snippet, the engines that found it and, when the engine says, a publication date; direct answers, summary boxes, suggestions, corrections and the engines that did not answer come with them.

## Settings

| Setting | |
|---|---|
| **Instance URL** | Required. The instance's address, with any path it is served under, e.g. `https://search.example.com` or `http://localhost:8888`. |
| **Safe search** | `off`, `moderate` (the default) or `strict`. |
| **Language** | Advanced. A language code such as `en` or `de-CH`; empty uses the instance's default. |
| **Engines** | Advanced. Engines to ask instead of the instance's defaults, separated by commas, e.g. `duckduckgo, wikipedia`. |
| **Username**, **Password** | Advanced. HTTP basic auth, for an instance behind a reverse proxy that asks for it. The password is stored encrypted and never shown again. |

## Preparing the instance

SearXNG serves only HTML until JSON is switched on. In the instance's `settings.yml`:

```yaml
search:
  formats:
    - html
    - json
```

Without it every search fails with `403`, and the addon's card says to add `json` to `search.formats`.

SearXNG's **limiter** (bot protection) may refuse an agent that searches often. On a private instance, turn it off (`server.limiter: false`) or let Vizier's address through in `limiter.toml`. A refused search comes back to the agent as an error to wait on; it does not mark the addon as failed.

Public instances almost always keep JSON off and the limiter on, so run your own: the [SearXNG Docker image](https://github.com/searxng/searxng-docker) is the quickest way.

## Status

The addon's card shows a failure the person must fix: the instance cannot be reached, it refuses JSON, it answers with a page instead of JSON (a wrong address or a login wall), or it rejects the username and password. The next successful search clears it.

## Building without it

The addon is behind the `addon-searxng` flag of `vizier-core`, on in every release build. See [Build Flavours](./build-flavours.md).
