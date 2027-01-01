---
name: plan
description: Plan how a spec will be built
---
Plan the spec this conversation works on. If there is none, say so and offer to write one. If it is not agreed yet, say what is left to settle and stop.

1. Read the spec, its approved mockups, and the code it will change. Follow the data through that code: what calls what, what is saved, what waits. Find what can be used again.
2. Find the decisions this spec rests on. A decision is a key one when a requirement fails if it is wrong, or when it is hard to change later: where data lives and its shape, what other programs will rely on, what waits for what, what happens when a part fails, who may see what, a new dependency. Most plans have one to three. Work out at least two real options for each; what nobody would choose is not one.
3. Don't guess where you can find out. When a key decision rests on something you have not seen work, try it now in a small way if that is quick. Otherwise its check is the first task.
4. Where something had to be found out, write `research.md` beside the spec, one entry each, and name the entry in the decision's `Why`. Leave the file out when there was nothing to find out.

```markdown
# Research: <Title>

## D1 - <The question>

- Found: <what is true>
- Source: <files, pages, what you ran>
```

5. Where other code, programs or saved data will rely on something new, write `contracts/<name>.md`, one for each interface: its shape, an example, and what it promises. Leave them out otherwise.
6. Write `plan.md`:

````markdown
# Plan: <Title>

<One or two sentences: the idea.>

## Design

**Today** <how it works now, and why that is not enough>.

**After this** <how it will work>.

```mermaid
flowchart LR
  Turn -- numbered --> Stream["Stream (AD1)"]
  Stream -- keeps --> Buffer["Last 500 events (AD2)"]
```

## Key decisions

### AD1 - <What was decided, in a few words>

- Serves: FR-001, FR-003
- Options:
  - **<The one you chose>** (chosen)
    - Good: <…>
    - Bad: <…>
  - <Another>
    - Good: <…>
    - Bad: <…>
- Why: <the reason, from the spec or the code>
- Costs us: <what we accept>
- To undo: <Easy or hard, and why>
- Wrong if: <something that can be seen or measured>

## Smaller choices

- **AD3** <What was decided>: <why>

## What it must stand up to

| Concern | Answer | Rests on |
|---|---|---|
| Failure | <…> | AD2 |

## What changes

| File | Change | Serves |
|---|---|---|
| `src/theme.ts` | New. Reads and saves the theme. | FR-001, FR-002 |

## Checks

| Proves | Check |
|---|---|
| FR-001.1 | `npm test -- theme-persist` |
| FR-001.2 | Person: read a page in both themes |
| AD1 | `npm run bench -- theme` |

## Risks

- <What could go wrong.>
  - Answer: <what we do about it>

## Project rules

- [x] <A rule from the project's instructions that this touches> (AGENTS.md)
````

- A small change with no key decision keeps the heading and says so: `None. <Why.>` It then needs no `Design`, `Smaller choices` or `What it must stand up to` either.
- The diagram shows the parts and what moves between them, and names each key decision on the part it shapes. Leave it out where one sentence says it.
- `What it must stand up to` has the ones that matter here: speed, size, failure, security, old data, many at once.
- `FR-001.2` is the second scenario of FR-001. Every scenario, success criterion and key decision has a check. A decision's check finds out whether its `Wrong if` came true.
- A check that is only a code span is a command that ends with exit 0 when it holds, and not before. Where no command can tell, write `Person:` and what to look at.
- `What changes` names every file a requirement rests on, whole paths from the project's folder: when one changes, what it proves is dropped.

7. Change the spec only where the person agrees: if planning shows a requirement is wrong or cannot be checked, ask first.
8. End by naming the key decisions in a sentence each, and ask the person to approve them in the plan. When they choose another option or ask for a change, rewrite everything that rests on it: the design, the files, the checks, the other decisions. Leave the words of the others alone where nothing changes, because a changed decision has to be approved again.

Do not write code or tasks yet.
