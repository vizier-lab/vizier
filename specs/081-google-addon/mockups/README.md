# Mockups: Gmail panel and WebUI connection

Drawn before any UI code (constitution: design before code). FigCraft was not used: this surface is Google's
CardService, not the WebUI, and the one WebUI piece reuses existing design components. ASCII is the medium
the constitution allows when a drawing tool is not the right fit.

## 1. Gmail panel — C2 contextual (message open)

```
┌──────────────────────────────────────────────┐
│  ◈ Archivist                        [ ⋮ ]    │
│  Acme renewal — Dana Whitfield               │
├──────────────────────────────────────────────┤
│  Dana Whitfield · 09:38                      │
│  "Attaching the revised terms; can we…"      │
│  You · 08:12                                 │
│  "Thanks — one question on clause 4."        │
├──────────────────────────────────────────────┤
│  Ask about this thread                       │
│  ┌────────────────────────────────────────┐  │
│  │ e.g. what did they change?             │  │
│  └────────────────────────────────────────┘  │
├──────────────────────────────────────────────┤
│  [ Summarise ]   [ Draft a reply ]   [ Ask ] │
│  Drafts only — Vizier never sends.           │
└──────────────────────────────────────────────┘
```

`Draft a reply` opens a one-field card for the instruction; the card then becomes C3.

## 2. Gmail panel — C3 working, then C4 answer

```
┌──────────────────────────────────┐   ┌──────────────────────────────────┐
│  ◈ Archivist                     │   │  ◈ Archivist                     │
│  Working…                        │   │  Summary                         │
├──────────────────────────────────┤   ├──────────────────────────────────┤
│  Reading 4 messages in this      │   │  • Terms raised 6% from March.   │
│  thread.                         │   │  • Clause 4 now excludes…        │
│                                  │   │  • They ask for a reply by Fri.  │
├──────────────────────────────────┤   ├──────────────────────────────────┤
│  [ Refresh ]                     │   │  [ Ask again ] [ Draft a reply ] │
└──────────────────────────────────┘   └──────────────────────────────────┘
```

Refresh re-reads the turn; it never starts a second one.

## 3. Gmail panel — C5 draft ready

```
┌──────────────────────────────────────────────┐
│  ◈ Archivist                                 │
│  Draft ready                                 │
├──────────────────────────────────────────────┤
│  "Hi Dana — thanks for the revised terms.    │
│   Clause 4 works for us; on price we can…"   │
│                                              │
│  Unsent, in this thread.                     │
├──────────────────────────────────────────────┤
│  [ Open draft ]            [ Regenerate ]    │
└──────────────────────────────────────────────┘
```

## 4. Gmail panel — C1 not linked

```
┌──────────────────────────────────────────────┐
│  ◈ Vizier                                    │
│  Not connected                               │
├──────────────────────────────────────────────┤
│  Link this mailbox to use your Vizier agent  │
│  on email. Nothing is read until you do.     │
│                                              │
│  Code:  K7QF-2M                              │
│  Open  https://vizier.example.com/connect    │
├──────────────────────────────────────────────┤
│  [ Copy code ]              [ Open Vizier ]  │
└──────────────────────────────────────────────┘
```

## 5. Gmail panel — C6 homepage

```
┌──────────────────────────────────────────────┐
│  ◈ Vizier                                    │
│  Archivist · watching, renewed 2 h ago       │
├──────────────────────────────────────────────┤
│  Acme renewal        Dana Whitfield   09:38  │
│  Q4 invoice          Billing          08:02  │
│  Standup notes       Sam              07:15  │
├──────────────────────────────────────────────┤
│  [ Open Vizier ]                             │
└──────────────────────────────────────────────┘
```

## 6. WebUI — Settings › Integrations › Google (connection card)

Reuses design `Card`, `StatusDot`, `DefinitionList`, `Button`, `Select`, `ConfirmDialog`; no new component,
so no new Storybook story is required. Both themes use existing tokens.

```
┌───────────────────────────────────────────────────────────────┐
│  ◈ Google                                              ● Live │
│  dana@acme.com · Archivist                                    │
├───────────────────────────────────────────────────────────────┤
│  Mode      Ingest                    Watch   watching         │
│  Policy    Draft a reply             Expires 10 Dec, 08:15    │
│  History   41 s ago (incremental)    Today   14 messages      │
│  Last sync 09:30 · reconciled                                 │
├───────────────────────────────────────────────────────────────┤
│  [ Change policy ▾ ]   [ Resync now ]   [ Disconnect ]        │
└───────────────────────────────────────────────────────────────┘
```

State variants, same frame:

- `needs_authorisation` — `● Needs authorisation`, one sentence ("Google revoked access. Reconnect to resume
  watching."), primary button **Reconnect**, `Disconnect` secondary.
- `passive` — `● Passive`, one line ("Another connection watches this mailbox; the panel still works here.").
- `failed` — `● Failed`, the last error and its time, **Retry**.
- `idle` — `○ Not connected`, **Connect Google account**.

## 7. Layout decisions recorded here (so code does not decide them)

1. The panel always names the agent in the header — a person with two agents must never wonder who answered.
2. The promise "drafts only" is printed on the contextual card, not hidden in help.
3. The connection card shows *age* of the cursor, not a timestamp alone: "41 s ago" is what tells an operator
   whether ingestion is alive.
4. Nothing in either surface shows a token, a client secret or a GCP project id.
