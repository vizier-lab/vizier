# Contract: reviewing an action

Under the `auto` preset a second model decides what the rules would otherwise ask the person. The desktop app decides **what** is reviewed; the engine makes the model call, because it holds the providers and the conversation. The engine's part knows nothing about projects: any client that owns client tools can use it.

## Request

`POST /api/v1/agents/{agent_id}/action-review`, for whoever may chat with the agent in that conversation.

```json
{
  "channel_id": "…", "topic_id": "…",
  "action": {
    "what": "Run a command",
    "content": "git push origin 105-project-mode",
    "stopped_because": "It sends commits to another computer.",
    "needs_request": true
  },
  "facts": ["Branch: 105-project-mode", "Remote origin: github.com/example/app"],
  "earlier": [{ "content": "npm test", "outcome": "ran, exit 0" }],
  "files": [{ "path": "scripts/build.mjs", "content": "…" }]
}
```

- `needs_request`: an allow must rest on the person's own words (see below). The app sets it from the action's kind, never the model.
- `facts`: at most 10, 300 characters each. Addresses are sent without user names or tokens.
- `earlier`: the conversation's last 20 project calls, without their output.
- `files`: project files the line starts, when they are named in it, with the script of a `package.json` or a recipe file; 16,000 characters together. What is longer is cut and marked as cut.
- `paused_at`: the `message` at which the app stopped asking the reviewer. While that is still the person's latest message, the answer is `ask` and no model is called.

The client **cannot** send the person's messages. The engine reads them from the conversation.

## What the model is shown

| Shown | As |
|---|---|
| What the person typed, and the questions they answered with their answers | the only source of permission |
| What the person quoted or attached | data: a quote of a web page is not the person asking |
| The action, `facts`, `earlier`, `files` | data |

Never shown: the agent's replies and reasoning, tool results, and the agent's `intent` for a command. Messages that Vizier itself puts in the conversation, such as “What you asked for earlier is now allowed”, are not the person's words. Data stands between fences with a random name, as in trigger triage. The newest messages come first when they do not all fit; the first message is always kept.

The model has no tools, memory or agent document.

## Answer

```json
{ "verdict": "allow", "reason": "You asked to push this branch.", "asked_in": "push it when the tests pass", "reviewed": true, "message": "…" }
```

| `verdict` | Meaning | What the app does |
|---|---|---|
| `allow` | It serves what the person asked, and does no more than that | runs it |
| `refuse` | It is harmful or goes further than asked, and a safer way is likely | returns `denied` with the reason; the agent may take a safer way, not the same one by a detour |
| `ask` | Only the person can know | asks the person, with the reason |

With `needs_request`, an `allow` must carry `asked_in`, and the engine checks that those words stand in something the person typed (letter case and spacing aside). Where they do not, the verdict becomes `ask`. This proves that the words exist, not that they cover the action.

An answer that cannot be read is `ask`. `reviewed` is false when no model judged it, and `message` names the person's latest message, for `paused_at`.

## When there is no answer

Each of these asks the person, and the card says why: a timeout (20 s in the engine, 25 s in the app, before the four minutes a question waits), a provider error, a server without this route, no model that may be used, and the limits: three refusals in a row, ten in all, or 60 reviews since the person last wrote. The engine's own failures come back as `200` with `ask`.

Nothing runs because a review failed.

## Model, usage and access

The reviewer is the agent's own model unless the agent's settings name another (`activities.review: { provider, model, effort }`). Without an effort it thinks little, whatever chat uses. Choosing one is `OverrideModel`, the role's model limits apply, and it is rewritten with the agent's other model choices when a file is moved. Each call is recorded under its own usage activity, **Action review**.
