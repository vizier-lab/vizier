# Data Guard

An example of a plugin that judges what agents do. It names words that must never pass, and words
that are taken out of what an agent says.

- A message with a refused word never reaches the agent, and its sender is told.
- A tool call with one doesn't run. Its result is `denied: …`, and the agent goes on.
- A result with one isn't read by the agent.
- Words to take out are gone from a reply before it is saved, shown or sent.

Words are found as they are written. Something that is encoded or split passes, so this shows how
a guard works and is not protection against somebody who means to get around it.

An administrator can require it for every agent. Work then stops while it can't answer.
