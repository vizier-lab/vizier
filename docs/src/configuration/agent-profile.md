# An Agent's Face

Every agent has a face: the small square in the rail, the agent switcher, Home and beside each of its replies. By default it is a **sigil**, a pattern of dots drawn from the agent ID, so it is the same everywhere. The agent's owner can change it.

## What you can choose

Open the agent's **Config** page. The **Identity** card holds the face and its controls.

- **Style**: Sigil (the default), Bauhaus, Ring or Pixel. Faces are always rounded squares.
- **Color**: Plain, or one of eight: red, orange, yellow, green, cyan, blue, purple and magenta. A plain sigil is black on white in a light theme and white on black in a dark one. A sigil takes the color as its background and draws its dots in the theme's lightest color, or its darkest when the lightest would be hard to see on that color.
- **Reroll**: draws a new pattern. **Use agent ID** next to it goes back to the pattern the agent ID gives.
- **Picture**: the last tile in Style uploads a picture of your own and shows it instead. Color still applies while a picture is chosen: it marks the agent's name and its work in a conversation, and leaves the picture as it is. Choosing any style brings the generated face back.

Changes to the face are part of the page's draft: they show on the Config page straight away and are saved with **Save changes**, like the other fields. If the face is all you changed, saving it **doesn't restart** the agent, so an agent in the middle of a reply carries on. Changing other settings in the same save restarts the agent, as it always did. Only the agent's owner (and anyone whose role manages every agent) can change a face; people it is shared with see it as it is.

## The name takes the color too

In a conversation the agent's own name is shown in its color: above each reply, in the trail line, in a consultation, in the Starting and error notices, in the empty-chat greeting, and in the agent's header on a phone and at the top of the sidebar. It is the same shade as the face, so a name and a generated face always match. An agent with a picture has its color too. Plain agents keep the normal text color, and names inside a message are not colored.

## Colors follow your theme

A color is a slot, not a fixed shade. Each person sees the shade their own [color theme](./themes.md) gives it, in light or dark mode, so a green agent is green for everyone but not the same green. Switching theme changes the shades and keeps every agent's choice.

## New agents

A new agent starts with a random color so a row of new agents is easy to tell apart. Pressing the face when creating an agent (Guided's first page, or Custom) shows the choices, including a picture of your own, and everything can be changed later in Config without restarting the agent.

## Over the API

`PUT /api/v1/agents/{agent_id}/profile` replaces the whole face and answers with what was saved:

```http
PUT /api/v1/agents/assistant/profile
Content-Type: application/json

{ "style": "ring", "color": "blue", "seed": "k3f9zq", "avatar_url": null }
```

| Field | Values |
|---|---|
| `style` | `sigil`, `bauhaus`, `ring`, `pixel`; absent means `sigil` |
| `color` | `plain`, `red`, `orange`, `yellow`, `green`, `cyan`, `blue`, `purple`, `magenta`; absent means `plain` |
| `seed` | 1 to 64 characters the pattern is drawn from; absent means the agent ID |
| `avatar_url` | an uploaded file's reference; absent or empty means no picture |

The same `profile` object is returned by `GET /api/v1/agents` and `GET /api/v1/agents/{id}`, and `POST /api/v1/agents` accepts it. Saving the config with `PUT /api/v1/agents/{id}` does not touch the profile or the picture, so a form opened before a change of face cannot undo it.
