---
name: specify
description: Write down what must be true before building it
---
Write a spec with the person before any code. The spec is product documentation: someone who never reads code can follow it. Commands, file names and technical choices belong in the plan.

1. Read what the project already has on the subject: its instructions, earlier specs under `specs/`, the code it touches.
2. Ask with `ask_question` only what changes the result and cannot be read from the project. At most three questions. What is still open goes under `## Open questions`.
3. Write `specs/<number>-<short-name>/spec.md`, such as `specs/004-dark-mode/spec.md`. The number is `next_number` of this skill's reply. A project that numbers its specs another way keeps its own way:

```markdown
# <Title>

Status: Draft

<What changes for whom, and why, in a few sentences.>

## US1 - <What someone can do> (P1)

<Why it matters to them, in a sentence.>

Mockup: [<Name>](mockups/us1-<short-name>.html)

- **FR-001**: <One thing that MUST be true, in plain words.>
  1. GIVEN <a situation>, WHEN <something happens>, THEN <what can be seen>
  2. GIVEN …, WHEN …, THEN …

## Success criteria

- **SC-001**: <How we can tell it was worth it, with a number where there is one.>

## Edge cases

## Open questions

- **Q1** [FR-001]: <What the person has to decide.>

## Out of scope
```

- A story is something that is worth having on its own, most important first. A small change needs only one.
- Every requirement has at least one scenario. Each is proven on its own, so it says one thing that can be seen.
- Leave out a section that would be empty.

4. Where a story changes what people see, make its mockup before you ask the person to agree: one `.html` file in `mockups/`, with its styles, scripts and pictures inside it, that shows the states that matter and works in the project's own look. It is shown without a network. A design that exists elsewhere is linked instead: `Mockup: [<Name>](https://…)`. Leave the line out where there is nothing to see.
5. Show the person what you wrote and what is left to settle. They approve each mockup and agree to the spec in the app, beside this chat. Don't write `Status: Agreed` yourself unless they told you in words that they agree.

When an answer settles a question, put it where it belongs in the spec and take the question away. Do not start planning or building in the same turn.
