---
name: clarify
description: Ask what a spec leaves open, before it is planned
---
Look for what the spec this conversation works on does not say. If there is none, say so and offer to write one.

1. Read it as someone who has to build it, and as someone who has to use it: who does what, what happens when it fails, what is empty, slow, large or done twice, who may not do it, what the words mean exactly.
2. Ask with `ask_question` about what would change the result, the most important first. At most five questions, each with the answer you would choose. Don't ask what the project already answers.
3. Put each answer where it belongs in the spec, in its requirements, scenarios or edge cases, and take the settled question away. Keep to plain words: no commands or file names.
4. Say what you changed. If something agreed before now means something else, say that first.

If nothing important is open, say so instead of looking for more.
