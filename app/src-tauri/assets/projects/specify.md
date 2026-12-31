---
name: specify
description: Write down what must be true before building it
---
Write a spec with the person before any code.

1. Read what the project already has on the subject: its instructions, earlier specs under `specs/`, the code it touches.
2. Ask with `ask_question` only what changes the result and cannot be read from the project. At most three questions.
3. Write `specs/<short-name>/spec.md`:

```markdown
# <Title>

Status: Draft

<What changes for whom, and why, in a few sentences.>

## Requirements

- **R1**: <One thing that must be true, that someone can check.>
  - Check: `<one command that exits 0 when it is true>`
  - Files: `<path>`, `<path>`

## Out of scope
```

A check that holds only one code span is a command. Where no command can tell, write the check in plain words, and the person confirms it. Name the files a requirement rests on: when one of them changes, its proof is dropped.

4. Show the person the requirements and ask whether they agree. Only once they do, set `Status: Agreed`.

Do not start building in the same turn.
