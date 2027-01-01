# Research: Agent Reactions

## R1. How the model calls it
**Decision**: a direct tool beside `think`, not a script function.
**Why**: every agent is in code mode, so any other tool is reached through `execute_python`. The
reaction would then be a script step in the trail (against FR-015), cost a lookup first, and hide
from the turn whether anything was reacted to. A direct call is one cheap step and its history
entry is a plain `ToolCall` the WebUI can skip.
**Rejected**: script function (above); a marker in the reply text (needs parsing, and cannot react
mid-turn).

## R2. Where it is offered
**Decision**: `available(ctx)` is true for `VizierChannelId::HTTP` conversations only. The direct
tool list is filtered by the session alone, so it is the same for every turn of a conversation.
**Why**: keeps the prompt cache, and the side chat shares the host's prefix (it runs with
`tool_choice: none`, so nothing is ever executed there). Task, trigger, dream, reflection,
subagent, consultation, inter-agent and platform conversations never see it.
**Rejected**: filtering by request kind (the list would change between turns); always listing it
and refusing at call time (offers it on Discord, against FR-021).

## R3. Naming a message
**Decision**: by its `sent_at`, which every person message already carries in its frontmatter.
Omitted means the turn's own message.
**Why**: nothing new in the prompt, replayed history is byte-identical, and it works for older and
mid-turn messages. Two messages in one second resolve to the later one.
**Rejected**: ids added to the frontmatter (changes every replayed message); "the Nth message back"
(the model miscounts).

## R4. The turn's own message
**Decision**: `chat_turn` puts the saved request's uid on `ToolContext` when a person wrote it
(`chat`, `audio_chat`, `prompt`). A delivery or woken turn has none.
**Rejected**: searching history at call time, which would pick an older message in a turn nobody
started by writing.

## R5. Person or agent
**Decision**: a `reactor_kind` column (`person` default, `agent`) inside the primary key.
**Why**: agent ids and usernames are separate namespaces and can be equal.
**Rejected**: an `agent:` prefix on the id (every reader would parse strings).

## R6. Which targets are allowed
**Decision**: `channels::reactions::apply` decides by reactor kind: a person targets an agent reply
(unchanged), an agent targets a person's message in its own conversation.
**Why**: one ingest path. Rooms later widen this one function.

## R7. Empty finish
**Decision**: `CompletionRequest.accept_empty`. The three dialects that raise "empty response" stop
doing so; the shared model code raises it, unless the request accepts empty. The turn sets the flag
while a reaction it added still stands.
**Why**: the retry and failover loops sit under the turn, so they must never see an error; the
usage of that completion is still recorded.
**Also needed**: no depth-exhausted fallback text, no audio reply, no "new reply" notification, no
reply bubble. History keeps the empty `Response`, which ends the turn; replay already skips empty
text.
**Rejected**: catching the error in the turn loop (too late, retries already happened); making the
tool turn-ending (the agent could not carry on working).

## R8. Restarted turn
**Decision**: on resume, rebuild the standing set from the recorded `react_to_message` results.

## R9. Testing offline
**Decision**: dummyplug gains `"quiet": true` on a tool request: after the tool result it answers
with no content.
**Why**: today it always echoes the result, so a reaction-only turn cannot be produced.
Several calls in one turn stay a unit-test matter.
