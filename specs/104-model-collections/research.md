# Research: Model Collections

Paths are under `crates/vizier-core/src/` unless they start with another folder.

## R1. Where the choice and the fallback live

**Decision**: Inside `VizierModel` (`agents/agent/model/`). It holds an ordered list of candidates, each a built real model with its own `ModelInfo`, and an index of the one in use. An ordinary choice is a list of one, so there is one code path. `llm/resolve.rs` and the dialects never see a collection.

**Rationale**: Chat rounds, checkpoints, side chats, reflections, dreams, `read_image` and trigger triage all go through `VizierModel::complete*`. Fallback written there reaches all of them. `info()`, `model_ref()`, `context_window()` and usage recording read the candidate in use, so the reply's stats and the usage events name the real model without changes at the call sites.

**Alternatives considered**: a new `CompletionModel` decorator beside `RetryingModel` (it cannot tell its caller which model answered, so stats, usage and context size would be wrong); fallback in the turn loop (there are two loops and four other callers, each needing a copy); expanding a collection in `llm/resolve.rs` (it returns one model, and is meant to stay the place for real ones).

## R2. How a collection is named in stored choices

**Decision**: A collection's id is a `ProviderId` of the form `collection.<8 hex>`, and a collection model's id is `m-<8 hex>`. Both are given once and never change. `RunChoice`, `ModelOverride`, `ActivitySetting`, trigger triage and `read_image` settings keep their shape. Custom providers may not take an id starting with `collection.`.

**Rationale**: `.` is allowed in a `ProviderId`, no catalogue provider uses that prefix, and stable ids make renaming free. Names are looked up where they are shown.

**Alternatives considered**: ids made from the name (a rename would have to rewrite every agent, trigger and saved chat choice); a new enum in place of `(provider, model)` (touches every stored type, the API and the proto).

## R3. When a collection is read

**Decision**: At the start of each piece of work. `model_of` reads the collection and builds the turn's `VizierModel`; it never reuses `self.model` for a collection. Built real models are cached per agent by (provider, model, effort), and the cache goes when the agent restarts, which already happens when credentials change. Places that use `self.model` directly today (the manual handover, `replay`, side chats) ask for the chat model instead.

**Rationale**: A saved change applies from the next message and never disturbs a running reply. It also works across machines, since every node reads the same database, with nothing to announce.

**Alternatives considered**: restarting agents on every change, as credentials do (a restart ends replies in progress).

`restart_users` and the "in use" check on a provider must count agents that reach the provider through a collection.

## R4. What counts as a failure

**Decision**: `complete_with_retries` returns a typed failure instead of only text. The text stays the same, so `ErrorKind::classify` keeps working.

| Seen | Reason | Try the next | Pause |
|---|---|---|---|
| 429 after retries | rate limited | yes | yes |
| 408, 5xx, transport, attempt timeout | unavailable | yes | yes |
| 401, 403, missing or ended credential (`LlmError::Config`) | key rejected | yes | yes |
| 402, or 400/429 whose body names credit, billing or quota | no credit | yes | yes |
| 404, or 400 naming an unknown model | model missing | yes | yes |
| 400/413 naming the context length | does not fit | yes | no |
| 403 whose body names moderation | refused | no | no |
| any other 400/422, undecodable body | request error | no | no |
| turn deadline | out of time | no | no |

Building a candidate can fail too (provider not connected, nothing listed). It is skipped with that reason and not paused, because each turn finds out at no cost.

**Rationale**: 401 and 402 are "permanent" for a retry against the same model, and are the best reasons to move to another.

**Risk**: the text markers for credit, unknown model and context length differ per provider. They sit in one table with a test per provider body.

## R5. Time

**Decision**: While another able candidate is left:
- an attempt that times out is not repeated;
- a `Retry-After` over 10 seconds is not waited for;
- one candidate may use at most half of the turn's remaining time.

The last candidate behaves as every model does today. `attempt_timeout` (5 minutes by default) and `prompt_timeout` keep their meaning.

**Rationale**: Four attempts of 5 minutes each would keep a person waiting 20 minutes for a model that is down.

## R6. Moving to another model partway

**Decision**: Completions are not streamed, so a failed step has shown nothing and there is no text to take back. Finished steps are in `history`. On a move, reasoning parts and `provider_data` written before the move are removed from the working history; the saved record is untouched. `StepRecorder` is given the new model so later steps are saved under the right writer.

**Rationale**: Signatures and encrypted reasoning only mean something to the model that wrote them. A resumed turn already continues a tool loop without them (`anthropic.rs::fit_thinking`).

**Risk, to check live**: newer Gemini models want a `thoughtSignature` on tool calls of the current turn. A move to Gemini in the middle of a tool loop may be refused. The same can happen today on a resumed turn. If it is refused, `gemini.rs` sends Google's documented placeholder for calls without a signature. The fake server cannot show this; it needs a real key.

## R7. Is a model able

**Decision**: Two checks, both free.
- **Images**: not able when `caps.image_input() == Some(false)`. Unknown counts as able.
- **Size**: not able when the chat's estimated size passes `checkpoint_threshold` of its window. Unknown window counts as able. The estimate is `current_context_size` of the last reply plus `usage::record::estimate_tokens` of the new message; after a checkpoint or with no earlier reply, everything is estimated.

If nothing is able, the usual model is used as today: images become a note and the chat is compacted.

A message read into a running reply (`read_steered`) is checked for images again, and the turn moves on if the model in use cannot read them.

## R8. The long-chat rule and compaction

**Decision**: The rule fits when the chat has passed 200,000 tokens **or no longer fits the usual model**. The checkpoint made at the end of a reply measures against the largest window among the usual model and the long-chat rules' models. A checkpoint in the middle of a reply measures against the model in use.

**Rationale**: With a usual model of 200k, compaction starts at 80%, so the chat never reaches 200k and the rule would never fit. This changes the wording of FR-016 and FR-023; the spec is updated.

## R9. Reading a message by topic

**Decision**: One call to the reader with the topics numbered, the message, and up to 4 earlier messages, each cut to 1,000 characters (the message itself to 4,000). It answers with one token: a number, `F` for a follow-up, or `0`. Anything else counts as unsure. No tools, no thinking level, one attempt, 5 seconds.

It is asked only when the walk through the rules reaches a topic rule. Rules above it that fit have already won. The answer names every topic decision at once, so it is asked once.

The previous choice is read from the stats of the last reply (`route.chosen`). If it is missing, or its model is gone or not able, the usual model is used.

A slow reader is not paused, since 5 seconds is our limit and not a sign that the model is down. A failure from the table in R4 does pause it.

**Safety**: The message is data in a fenced block, and the only effect of the answer is a choice among models the administrator put in the collection.

**Alternatives considered**: embeddings against each topic (needs an embedding model, which is optional, and a threshold nobody can explain); letting the usual model decide (pays for the large model and adds a round).

## R10. Pauses

**Decision**: `ModelPauses` on `VizierDependencies`, in memory like `Refusals`: (provider, model) to the time it ends, 5 minutes after the failure. Read only when a collection chooses. An agent restart clears it on that node, which covers a changed key.

**Alternatives considered**: the bus's shared state (one more thing that can fail in order to save one failed call per machine); the database (same, and nothing here needs to survive a restart).

## R11. Role limits

**Decision**: `Role.models: Option<Vec<ProviderId>>`; `None` is every provider. It holds collection ids and provider ids alike. One module, `model_access.rs`, answers:

- `for_agent(storage, config)`: the owner's role;
- `for_person(storage, user_id)`: that person's role;
- `Allowed::permits(&ProviderId)`.

System roles and agents without an owner are not limited. An owner whose account is gone counts as no owner. A storage error refuses.

It is asked twice: by the service when a model is set, and by the engine when work starts. The service only checks models that change, so a stopped agent can still be renamed. The engine check is in the function that builds every `VizierModel`, before the collection is opened, so the check sees the collection and not what is inside.

For a chat override the person is `VizierRequest.sender`, set only by code that authenticated them. A temporary worker hired in such a turn carries the choice; it is checked against its `principal_user_id`, or the owner when there is none.

**`read_image` and trigger triage** also run a chat model that an agent's owner picks. Left out, they would be a way around the limit, so they follow the owner's role. They accept collections for the same reason: a role may have nothing else.

**Alternatives considered**: a permission string per provider (roles hold a fixed list of permissions, and "every provider, also later ones" cannot be said); checking only when a model is chosen (does not stop existing agents, which was decided against).

## R12. Showing stopped work

**Decision**: A new `ErrorKind::ModelNotAllowed`, with a message that names the model. An agent's response gets `stopped_work`, computed and not stored: which activities cannot run and why (`not_allowed` or `missing`). A missing collection model builds a `VizierModel` that only answers with that error, so the agent itself starts and its other work goes on.

A reflection that cannot run stays due and does not count as a failed attempt.

**Rationale**: Computed state cannot go stale, and "allowed again" needs no action.

## R13. What a reply says about its model

**Decision**: `VizierResponseStats` gets two optional fields. `route` says which collection model was used, which real model was chosen, and why (`rule` or `fallback`); it is there for every reply through a collection, because R9 reads it, and the WebUI shows something only when there is a reason. `also_used` lists tokens per other real model, the reader included, and is present only when more than one worked.

**Rationale**: The WebUI prices a reply from its stats with one model. After a move, that price would be wrong. The usage page reads usage events, which are already right per call.

The reader is recorded with a new `UsagePurpose::Routing`, counted under the activity of the turn it served.

## R14. Listing collections as providers

**Decision**: `GET /catalogue/providers?kind=chat` includes collections with `origin: "collection"`, and `GET /catalogue/providers/{id}/models` lists a collection's models. Other kinds leave them out. Both take `for_agent=<id>` to answer with the owner's limits; without it they answer with the caller's. People with `settings:providers` who ask without `for_agent` get everything.

A collection model's limits and abilities are its usual model's; it reads images if any model in it does.

**Rationale**: Every picker already works from these two calls.

## R15. Testing without keys

**Decision**: Rust tests run small local HTTP servers as custom providers: one that answers, one that returns a chosen status, one that never answers, one that replies with a fixed reader token. The quickstart uses the `dummyplug` provider as the working model and a custom provider on a closed port as the failing one. The dummyplug server accepts any model name, so two names on it stand for two models. Topic rules need a real model for judging quality (SC-004); that step is marked live.

## R16. Agent files and Metavizier

**Decision**: A collection travels with the agent as a requirement (R24). Agent changes made through Metavizier go through `agent_patch::chat_model` and are covered by the service check.

## R17. Image models: where the choice lives

**Decision**: In `VizierImageGen` (`image_generation/mod.rs`), the one thing `image_generate` calls. For a real model it stays as it is, built when the agent starts. For a collection it opens the collection on each call, builds the candidates in order and calls them until one draws. Rules, pauses, order and the reader are the same code as chat (`route.rs`, `reader.rs`, `pauses.rs`), which therefore works on a list of real models with an "able" check per kind, and knows nothing of `VizierModel`.

**Rationale**: Chat and image calls differ in request, answer and metering, so one type for both would be branches throughout. What they share is choosing, and that is shared.

**Alternatives considered**: opening the collection when the agent starts, as real image models are (a saved change would need a restart, and a missing collection would stop the agent from starting).

## R18. How an agent names an image collection model

**Decision**: `ImageGenToolSettings` gets `collection: Option<{ id, model }>`. When set, it is used instead of `provider` and `model`; `size` still applies. `RealModel.provider` maps to an `ImageGenProvider` through one function, the reverse of `credentials()`.

**Rationale**: `provider` is an enum in the REST schema and the gRPC proto. Letting it hold any id would change its type for every client; an added optional field does not.

An older client that saves the whole settings object without the field removes the choice, as with any field it does not know.

## R19. Which image models exist

**Decision**: Only OpenRouter and Bedrock have a list to pick from; for the others the id is typed, as today. So a real image model is checked for a provider that draws and is connected, and a model id that is not empty. A wrong id shows up as "model missing" and falls back.

## R20. Image failures and time

**Decision**: The image clients turn `LlmError` into text today (`err("image generation", e)`). They return the typed failure of R4 instead, so one table decides for both. Differences:

- A 400 that names moderation, safety or content policy is a refusal and does not move on.
- A 400 that names the size moves on without a pause.
- A reply with no image counts as unavailable, except when it says the request was blocked.

There is no retry today and none is added. While another able model is left, one call may use at most half of the time the tool call has left, and never more than 5 minutes.

**Risk**: a provider can charge for a picture that came too late. The limit is long, so this is rare.

## R21. Is an image model able

**Decision**: By how many reference images it takes, from the table already in the docs, moved into one function beside `ImageGenProvider`:

| Provider | Takes |
|---|---|
| Hugging Face, Hyperbolic, Together | 0 |
| xAI | 1 |
| Bedrock | 5 |
| OpenAI | 16, and 0 for `dall-e` models |
| OpenRouter, Venice, dummyplug | not known here: counts as able |

A size that is not `WxH` is only sent to OpenRouter and Venice, which understand tiers and ratios. Others get no size.

## R22. Image rules

**Decision**: `topic` and `references`. The reader gets the picture's prompt as the message, no earlier messages, and is not offered `F`. A follow-up such as "make it bluer" reaches the tool as a full prompt written by the agent, usually with the earlier picture as a reference, so `references` covers it.

## R23. Role limits for images

**Decision**: The same list and the same check (R11), by the owner's role, when `image_gen` is on: once when the setting is saved, and on each call. A refusal is the tool's error; the tool stays in the agent's list, so the agent can say why it cannot draw. `stopped_work` and the role check gain the work `image_gen`.

Providers that only make media (Hyperbolic) appear on the role page when connected, since they are now something to allow.

## R24. Collections in agent files

**Decision**: `Requirements` in the Vizierfile gets `collections`, a list left out when empty. Every choice in the file that names a collection (the agent's own, activities, `read_image`, `image_gen`, and the triage of each exported trigger) is rewritten to a name that only means something in the file: `collection.1`, `m-1`. One function walks all of them, used by export, inspect and import, so a new place that takes a model is added once.

**Matching** is by the collection's name, then the model's name and kind, regardless of case. Names are already unique in an install.

**Import**: `inspect::plan` answers for each collection `here`, `will_create` or `unavailable` with a reason, and rewrites references to a collection that is `here` to its real ids. The page sends file references back for one that will be made. On Create the server works the state out again, creates what is still used through a function in `service/collections.rs` that shares its validation but accepts models that are not connected, and replaces the references with the new ids before the agent's config is checked and stored. `Staged` keeps the ids it made; undoing removes them, unless another agent has begun to use one.

If two imports make the same collection at once, the unique name lets one win and the other uses it when the needed model is there.

**The whole collection travels**, not only the models used. Otherwise the first import would make a partial collection, and a second agent that needs another model of it could not be served, because existing collections are not changed.

**Format**: stays the same. An older Vizier lists the key among those it does not know and shows the model as not connected.

**Alternatives considered**:
- Matching by id: reliable after a rename, but files must not hold identifiers of the install they come from (087, FR-005).
- Adding the missing model to the existing collection: an import of one agent would change what others can choose, and what limited roles allow.
- Making a second collection, "Team models 2": copies pile up with every import.

**Trust**: a file is untrusted. What it holds goes through the same validation and limits as the REST body, and the person sees the models, rules and reader before anything is made, since a reader and a fallback receive messages.
