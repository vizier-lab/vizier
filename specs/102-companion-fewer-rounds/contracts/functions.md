# Contract: functions that call lent tools

## Saving

| Who saves | Name a client has lent this agent | Name nobody has offered |
|---|---|---|
| The agent in a chat | accepted | `unknown_tool` |
| A dream or reflection | accepted (was `unknown_tool`) | `unknown_tool` |
| A person on the Functions page | accepted (was `unknown_tool`) | `unknown_tool` |

Saving outside a chat still never runs the function.

## Calling

Where the tool isn't there, the call fails with:

```text
computer_do is available only in some conversations: the person's app offers it, and this conversation doesn't have it.
```

## API

A function's list and detail payloads gain `lent_tools: string[]`: the lent names it calls, directly or through other functions. Empty for most. `needs_attention.missing` no longer contains them. The payload is untyped JSON in the OpenAPI document, so the schema and gRPC proto should not change; `proto_in_sync` confirms it.

## Mockup (to approve before building)

Quiet, beside the existing "Needs attention" pill, which stays for real problems. In the list:

```text
┌──────────────────────────────────────────────────────────────┐
│ fill_timesheet                              v3        [ on ] │
│ Fills this week's hours and saves                            │
│ Works only where the app offers computer_do                  │  ← small, muted text
└──────────────────────────────────────────────────────────────┘
```

On the function's page, an info notice in place of the failed one:

```text
┌ i  Works only in some chats ─────────────────────────────────┐
│ It uses computer_do, which the desktop app offers in         │
│ Companion. Anywhere else, a call fails at that step.         │
└──────────────────────────────────────────────────────────────┘
```

For tools other than Companion's: "which an app or page offers in some chats".
