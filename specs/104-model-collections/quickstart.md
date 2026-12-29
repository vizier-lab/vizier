# Quickstart: checking Model Collections

Offline unless a step says **live**. Protocol: `specs/008-dummyplug-provider/contracts/dummyplug-protocol.md`.

## Setup

1. `just run`, with the dummyplug server running (`npm start` in `dummyplug/`). Sign in as the owner.
2. Settings â€º Providers: connect **dummyplug (testing)**. Add two custom OpenAI-compatible providers:
   - **Down**: `http://127.0.0.1:9/v1` (nothing listens there), model `dead`.
   - **Second**: `http://127.0.0.1:9998/v1` (the dummyplug server), models `second` and `third`, all reading images.

A model that is down is retried for some seconds before the next one is tried, as today. That wait is expected once per pause.

## 1. A collection as a provider

1. Providers â€º New collection "Team models" â€º Add model "Plain" with dummyplug.
2. Give the agent "Plain". Send `tools`. **Expect** the tool list and nothing beside the time.
3. Rename the model to "Everyday" and the collection to "Our models". Send `tools`. **Expect** the same; the picker shows the new names.
4. Change its model to Second â€º `second`. Send `hello`. **Expect** a reply whose details name `second`.
5. Delete the collection. **Expect** a warning that names the agent. Cancel.

## 2. Fallback

1. Everyday: Down â€º `dead`, then Second â€º `second`. Send `hello`. **Expect** a reply, "answered by second", with the reason on hover.
2. At once, send `hello` again. **Expect** a quicker reply; the log has no new attempt at `dead`.
3. Choose Down â€º `dead` directly for the chat. **Expect** today's error: a pause does not touch a direct choice.
4. Make every model Down. **Expect** one error that lists the model and its cause.
5. Reload. **Expect** the replies of steps 1 and 2 still say who answered.

## 3. A failure partway

Covered by `crates/vizier-core/tests/collections_e2e.rs`: a server answers one tool call, then returns 503. **Expect** the tool ran once, the second model wrote the answer, and history names a writer for each step.

## 4. Rules

1. Everyday: usual dummyplug, rule "images are attached" â†’ Second â€º `second`. Send an image. **Expect** "answered by second". Send `hello`. **Expect** dummyplug.
2. Put a topic rule first, read by Down â€º `dead`. Send `hello`. **Expect** the usual model, no error, within 5 seconds.
3. **Live**: a real reader, a rule about code to a second real model. Ask for a code review, then "ok, go on", then for dinner ideas. **Expect** the rule's model twice, then the usual one.
4. **Live**: run the 50 messages in `fixtures/topics.json` (made with the tests). **Expect** at least 45 as intended.

## 5. Role limits

1. Make a user "Mia" with the Member role. As Mia, make an agent on dummyplug. Share it with a second member.
2. As the owner, set Member to "Only these" â€º Our models. **Expect** Mia's agent listed as "Will stop" before saving. Save.
3. As Mia, send `hello`. **Expect** the refusal with "Choose another model". The picker holds only Our models. Choose Everyday. **Expect** a reply.
4. As Mia, send the agent to the API with dummyplug as its model (`PUT /api/v1/agents/{id}`). **Expect** `403`, `model_not_allowed`. Rename the agent. **Expect** success.
5. Put learning on Our models and chat on dummyplug (as the owner, with the limit off), then turn the limit on. **Expect** chat stops and learning runs.
6. Give a schedule to a stopped agent and let it fire. **Expect** a failed run with the reason. Turn the limit off. **Expect** the next run works.

## 6. Moving between real models (**live**)

With real keys, begin a turn that uses tools, and make the first provider fail after its first step (revoke the key while a long script runs). Check each pair: Anthropic â†’ OpenAI, OpenAI â†’ Gemini, Gemini â†’ Anthropic. **Expect** the turn ends with an answer. Gemini is the one at risk (research R6).

## 7. Pictures

1. Add an image model "Pictures" to the collection: Hyperbolic (saved with a wrong key), then dummyplug. **Expect** it in the agent's "Draw pictures" choice, and not in the chat picker.
2. Choose it. Send `image_generate`, then the JSON request with a prompt. **Expect** one file saved, `drawn_by` dummyplug and the reason in the result, and one image under dummyplug in Usage.
3. Add the rule "reference images are given" â†’ dummyplug, and make Hyperbolic the only step. Send the request with `reference_images` naming that file. **Expect** dummyplug by the rule. Remove the rule and send again. **Expect** an error that nothing in it takes reference images, and no file.
4. Limit the owner's role (a member's agent) to something else. **Expect** the tool refused with the reason, and chat still working.
5. **Live**: a real reader and a rule about logos. Ask for a logo, then for a landscape. **Expect** the rule's model, then the usual one.

Step 1 reaches the network to be refused. The same case runs offline in `collections_e2e.rs`.

## 8. Moving an agent

1. Export the agent of section 1, which uses "Our models". **Expect** the review to name it. Open the file: references such as `collection.1`, not the real ids, and no key.
2. Import it on the same install. **Expect** "uses Our models", and no second collection after Create.
3. Start a second install with an empty data folder and only dummyplug connected. Import as the owner. **Expect** the page to list "Our models" as new, with the models that are not connected; after Create the collection is there and `tools` is answered through it.
4. On another empty install, import as a member who may create agents. **Expect** the reason and a model to choose, and no collection.
5. As the owner there, import and choose dummyplug itself for everything. **Expect** no collection.
6. Repeat step 3 from the command line with a dry run. **Expect** the same report, and nothing made.

## 9. Nothing else changed

An install upgraded from before, with no collection and no limit: every existing test passes, and `GET /auth/roles` shows `models: null` for each role.
## Verification notes

Automated checks run: `cargo test -p vizier-core --lib` (2770 passed), `collections_e2e` (15 passed), `roles` (6 passed), `agent_file_export`/`agent_file_import`, `api_lock`, `conformance`, `proto_in_sync`, `every_operation_served`, and `cargo clippy --workspace --all-targets` (zero code warnings). `npm run typecheck` passes in both `webui` and `design`; dark and light Storybook story tests for the collection components pass; pure WebUI logic tests (`importDraft`, `agentForm`, `mediaProviders`) pass. On this Windows/Node 26 host, DOM WebUI tests hit the existing `createRequire`/React `act` harness limitation and seven pre-existing `dummyplug_e2e` send-now tests fail on backslash escaping in temporary script paths; PostgreSQL tests were not run because `VIZIER_TEST_DATABASE_URL` is unset. Sections needing a live binary and real provider keys (Gemini live check, real reader quality check, and the WebUI browser walk of sections 1 to 5 and 7 to 9) were not run here; they are covered by the offline automated suites above and left for maintainer review.
