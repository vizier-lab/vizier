# WebUI contract: addresses and behaviour

| Address | Shows | Notes |
|---|---|---|
| `/` | Home: greeting, message box, Waiting, Recent, dots | With no agent: the first run (step 1 provider, or step 2 Guided page 1 when a provider is connected). Without `agents:create`: a note saying who can create one |
| `/?new=1` | the "How do you want to set it up?" choice over the current screen | kept for old links and every New agent button |
| `/?new=1&step=…` | today's links into creation | open Guided at the matching page |
| `/agents/new` | Custom, as a page | was a redirect to `/?new=1`; also where Guided's "Custom" goes, with the draft |
| `/{agent}/config` | the one settings page | `?tab=config|models|prompt|sharing|danger` scrolls to that section, so old links keep working |
| `/{agent}/integrations/addons` | unchanged | its self-management switches stay and still apply at once |

## Behaviour every screen keeps

- Every dialog, the agent choice and the addon catalogue have a visible close, close on Escape and on an outside press (design `Dialog`/`SlideOver` or `useDismiss`).
- Each works with the keyboard alone, in both themes, and at 375 px.
- Leaving Config or Custom with unsaved changes asks first. The browser's own prompt covers reload and close.
- Guided keeps the draft when moving between its pages. Cancel throws it away after asking, if anything was filled in.
- A refused create keeps everything filled in and shows the server's reason on the field or step it is about.
