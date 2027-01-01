# Changelog

All notable changes to this project will be documented in this file.

## [0.20.6] - 2027-01-01

### 🚀 Features

- *(collections)* Semantic topic pre-classifier before the reader
- *(app)* Add project mode (#302)
- *(usage)* Show what a reply's images cost in the chat
- *(app)* Home, one Import for agents and apps, and better apps (#303)
- Let agents react to messages in personal chats (#304)
- Give people a profile with a face, a card and notes for agents (#305)

### 🐛 Bug Fixes

- *(providers)* Retry empty completions and fix collection routing edge cases
- *(notifications)* Open app conversation notifications in the app
## [0.20.5] - 2026-12-30

### 🚀 Features

- *(design)* Enrich the agent portrait with capabilities, id, owner and the metavizier crown
- *(webui)* Show the enriched agent portrait in guided, config, details and hover
- *(providers)* Add model collections with fallback and routing (#300)

### ⚙️ Miscellaneous Tasks

- Bump version to 0.20.5
## [0.20.4] - 2026-12-29

### 🚀 Features

- *(webui)* Give replies the tactile look and the theme's colours
- *(webui)* Make the prompt ruler a wheel with a preview of each turn (#295)
- *(webui)* Move downloads out of notifications and quiet the chat's side notes
- *(notifications)* Filter by category and show only chat replies and failures in the WebUI (#296)
- *(design)* Shade the prompt ruler over a background
- *(providers)* Draw images with a BytePlus Agent Plan subscription (#298)
- *(providers)* Chat and embeddings with a BytePlus Agent Plan subscription (#299)
- *(webui)* Show an agent's portrait on hover, wherever its face or name is
- *(webui)* Light picture cards and the file preview from the picture
- *(webui)* Let the page melt under its title, with the agent's color in chat
- *(webui)* Show a person's attachments like the agent's
- *(webui)* Stand every sign-in screen on the board of dots
- *(design)* Drop the sheen that crossed an agent's portrait
- *(agents)* Drop an agent's file to import it, and export chats with their files (#301)

### 🐛 Bug Fixes

- *(webui)* Remove the new version pop-up
- *(webui)* Wrap long words and draw the formatting replies use
- *(http)* Keep proxies from adding scripts to agent pages
- *(design)* Keep the crop preview's picture in development
- *(webui)* Keep the chosen color of an agent with a picture
- *(design)* Stop rail tiles bouncing when a folder opens

### ⚡ Performance

- *(webui)* Open a conversation without dropping frames

### ⚙️ Miscellaneous Tasks

- *(release)* Build macOS in its own run
- Bump version to 0.20.4
## [0.20.3] - 2026-12-28

### 🚀 Features

- Adjust appearance menu arrangement

### 🐛 Bug Fixes

- *(http)* [**breaking**] Check who may read an uploaded file (#294)

### ⚙️ Miscellaneous Tasks

- Bump version to 0.20.3
## [0.20.2] - 2026-12-27

### 🚀 Features

- *(webui)* Style Markdown in the message box as it is typed
- *(companion)* Do several steps in one call and say what changed (#291)
- *(webui)* Make Home quiet: what waits, a message box and the agents' faces
- *(webui)* Draw work nobody typed as a closed divider
- *(design)* Make controls keys and wells, and add custom backgrounds (#293)

### 🐛 Bug Fixes

- *(webui)* Shape loading skeletons like their pages, and show one while a chat loads
- *(core)* Push a woken turn's reply to the conversation it runs in
- *(webui)* Draw plain sigils in black and white in every theme

### 🧪 Testing

- *(design)* Give the work divider its inventory id

### ⚙️ Miscellaneous Tasks

- Bump version to 0.20.2
## [0.20.1] - 2026-12-27

### 🚀 Features

- *(live-voice)* Steer by voice, mute, and turn spoken replies on or off (#284)
- *(webui)* Replies to words and files, starters, day labels and send motion in chat (#285)
- *(design)* Offer every emoji in the reaction picker
- *(files)* Safe file serving, smaller pictures, upload progress and limits (#286)
- *(design)* Let the waveform say what a call is doing
- *(app)* Switch the web browser and Companion in the app's settings (#287)
- *(agents)* Share session files with subagents and consulted agents (#288)
- *(agents)* Move the running script to the background on send now (#289)
- *(voice)* Run local speech models on the user's device, and call speech on the worker (#290)

### 🐛 Bug Fixes

- *(design)* Make the story tests pass again
- *(webui)* Order a spoken steer where the running turn read it
- *(webui)* Open the transcript of a person's voice message by default
- *(webui)* Put the call row away when the person ends the call
- *(app)* Say a file is too large when the server's refusal is lost

### ⚡ Performance

- *(webui)* Draw a reopened chat from memory while it is read again

### 🧪 Testing

- *(fleet)* Stop expecting a live lease when the leader steps down

### ⚙️ Miscellaneous Tasks

- Bump version to 0.20.1
## [0.20.0] - 2026-12-25

### 🚀 Features

- *(core)* Share loaded local models between agents and calls (#273)
- A model and thinking effort per activity, with saved reasoning (#275)
- *(webui)* Pick what an agent export holds and show import progress (#274)
- *(chat)* Send any waiting message now by cutting off the running step (#276)
- Channel conversations under Connections, and the model named in the composer (#277)
- *(chat)* Keep the composer's text above its tools at every width
- *(chat)* Open the slash and link lists inside the composer
- *(chat)* List the model in use first in the model picker
- Remote mode, the desktop app's tools from your other devices (#280)
- *(secrets)* Use secrets in connections, and global secrets for global MCP servers (#281)
- *(webui)* Make the copy neutral and lighthearted
- Change the tagline to "Your own inner circle."

### 🐛 Bug Fixes

- *(design)* Open the emoji picker above its button when there is no room below
- *(companion)* Keep Send in the tool row and open the models under the message box
- *(docker)* [**breaking**] Generate the login secret and keep data in /data

### 📚 Documentation

- Amend constitution to v2.7.0 (API changes carry their proto)

### 🧪 Testing

- *(webui)* Skip animations in the channel conversations test

### ⚙️ Miscellaneous Tasks

- *(release)* [**breaking**] Drop Intel macOS builds and run slow CI checks nightly (#278)
- Skip CI on the release's version bump (#279)
- Bump version to 0.20.0
## [0.20.0-rc.1] - 2026-12-24

### 🚀 Features

- *(design)* Replace sidebar agent card with two-line header
- *(webui)* Make app window headerless with toggleable side chat
- *(app)* Desktop client mode for server accounts (#266)
- *(apps)* [**breaking**] Keep apps in the desktop app and reach them through client tools (#267)
- *(app)* Add companion mode (#268)
- Add changeable shortcuts and more search commands
- *(webui)* Slim the composer and promote files from their preview
- *(chat)* Send a queued message now, and clear it once it is read
- *(webui)* Use the agent's color in the composer and light it only while working
- *(webui)* Slim the page header and make it solid on scroll

### 🐛 Bug Fixes

- *(webui)* Render TeX inline and display math delimiters
- *(app)* Skip updater signing in app-debug
- *(webui)* Keep a busy conversation connected after leaving it
- *(apps)* Keep app chats out of the main conversation list
- *(app)* Show the chat's trail, title and steering in the companion island
- *(app)* Press Enter in the control it is for in companion mode
- *(app)* Make agents look at the shared window before opening their own browser

### 🚜 Refactor

- *(app)* Name the companion mode addon Companion

### 📚 Documentation

- *(agents)* Add feature map for locating feature entry points

### ⚙️ Miscellaneous Tasks

- Remove unused mockups
- Bump version to 0.20.0-rc.1
## [0.19.0] - 2026-12-21

### 🚀 Features

- *(agents)* Learn after each chat and keep a learning journal (#259)
- *(cleanup)* Delete old conversations and files on a schedule (#260)
- *(agents)* Export and import agents as a .vz archive or a Vizierfile (#261)
- *(webui)* Regroup the sidebar, pin chats, deliver reply files as cards (#262)
- Add omnisearch (#264)

### 🐛 Bug Fixes

- *(grpc)* Serve the cleanup operations over gRPC
- *(learning)* Count silent reads as chat activity for reflections
- *(release)* Bump every workspace crate's version requirement

### 🧪 Testing

- *(learning)* Expect a silent-read chat to come due and stay unread
- Make the leader failover and app function tests timing-proof

### ⚙️ Miscellaneous Tasks

- Bump version to 0.19.0
## [0.18.3] - 2026-12-17

### 🚀 Features

- *(webui)* Draw mermaid diagrams with Pele, with zoom, source and full screen
- *(webui)* Open side panels beside the page and float form footers
- *(webui)* Drop the chat indent and draw activity closer to the text
- *(webui)* Open a bundle on the memory map as a map of its documents
- *(webui)* Build the settings pages from the agent pages' rows and sections

### 🐛 Bug Fixes

- *(webui)* Outline the Cancel button in the remaining form dialogs
- *(voice)* Share one Whisper model between agents and live calls

### 📚 Documentation

- Describe the WebUI's design system in DESIGN.md

### ⚙️ Miscellaneous Tasks

- Bump version to 0.18.3
## [0.18.2] - 2026-12-16

### 🚀 Features

- Switch integrations off and share MCP servers install-wide (#258)
- *(webui)* Calmer agent pages (#257)

### ⚙️ Miscellaneous Tasks

- Bump version to 0.18.2
## [0.18.1] - 2026-12-15

### 🐛 Bug Fixes

- *(grpc)* Build the API from vizier-schema's packaged proto
- *(channels)* Start a bot whose reader lease is won during startup
- *(fleet)* Show no connection time for a bus the node serves itself

### 📚 Documentation

- *(fleet)* Move the sample clusters to examples/fleet
- *(fleet)* Correct how to build an image of the checkout

### 🧪 Testing

- *(triggers)* Wait for the untriaged event's run instead of racing it

### ⚙️ Miscellaneous Tasks

- Bump version to 0.18.1
## [0.18.0] - 2026-12-15

### 🚀 Features

- *(fleet)* Run vizier as a cluster of roles over NATS, with a gRPC gateway (#255)
- *(fleet)* Vizier's own bus, master role and draining (#256)

### 🐛 Bug Fixes

- *(cli)* Run the server binary on Windows

### ⚙️ Miscellaneous Tasks

- Bump version to 0.18.0
## [0.18.0-rc.1] - 2026-12-13

### 🚀 Features

- *(app)* [**breaking**] Run the desktop app on Tauri 3's Chromium and drive the agent's browser over CDP (#243)
- *(agents)* Let an owner choose an agent's face (#244)
- *(webui)* Shadow the status pills and color the live spinner by agent
- *(addons)* Add a SearXNG search addon behind `addon-searxng` (#245)
- *(webui)* Save the rail order and group tiles into folders (#247)
- *(addons)* [**breaking**] Add Metavizier, an addon that lets an agent manage agents for the person asking (#249)
- *(webui)* Home as a starting page, simpler agent setup and one-page Config (#250)

### 🐛 Bug Fixes

- *(webui)* Bring back Home's header bar and full activity panel
- *(webui)* Build Custom and Config as the mockup draws them (#251)
- *(ci)* Pass the flag-alone and app release builds
- *(ci)* Pin the AppImage helper sources quick-sharun downloads

### ⚙️ Miscellaneous Tasks

- Bump version to 0.18.0-rc.1
- Bump version to 0.18.0-rc.1
- Bump version to 0.18.0-rc.1
- Bump version to 0.18.0-rc.1
- *(release)* [**breaking**] Drop the Intel macOS desktop app build (#253)
- Bump version to 0.18.0-rc.1
## [0.17.3] - 2026-12-09

### 🚀 Features

- *(app)* Give agents a browser of their own (#240)
- *(webui)* Replace the composer deck with status pills (#242)

### 🐛 Bug Fixes

- *(webui)* Drop the saved-file cards under the activity trail
- *(tools)* Tell the agent both ways to send a file

### ⚙️ Miscellaneous Tasks

- Bump version to 0.17.3
## [0.17.2] - 2026-12-08

### ⚙️ Miscellaneous Tasks

- Bump version to 0.17.2
## [0.17.1] - 2026-12-07

### 🚀 Features

- *(app)* Show progress while an update installs (#238)
- *(webui)* A quieter activity trail, and files as a strip of cards (#239)

### 🐛 Bug Fixes

- *(users)* Allow only one superadmin (#237)

### 🧪 Testing

- *(bedrock)* Read the reference limits from the shipped catalogue

### ⚙️ Miscellaneous Tasks

- Bump version to 0.17.1
## [0.17.0] - 2026-12-06

### 🚀 Features

- *(shell)* Run the Shell addon from the home directory
- *(setup)* Download progress for local models and a toast when one starts
- *(apps)* [**breaking**] Build apps from many files, staged and saved as one version (#233)
- *(access)* [**breaking**] Per-sharee grants and install-wide roles (#234)
- *(whatsapp)* Make the allowed numbers and group chats optional
- *(agents)* Nudge the agent toward workers, background scripts and functions
- *(design)* Light the composer and its deck from above
- *(webui)* Move the chat model picker under the composer
- *(webui)* Put the context ring on the deck's lip and always show the keys hint
- *(webui)* Let agents customize the interface, starting with themes
- *(webui)* Let a theme's accent and palette reach the interface
- *(webui)* Float the chat header over the messages as fading glass
- *(design)* Turn an emerald ring round the idle composer
- *(design)* Circle a comet round the composer of a new chat

### 🐛 Bug Fixes

- *(webui)* Keep the text of links to other sites
- *(webui)* Show the agent's uploaded picture in chat
- *(design)* Draw an open tooltip on the body so clipping parents can't crop it
- *(webui)* Show the context ring on a new chat

### 🚜 Refactor

- [**breaking**] Remove projects and coding mode (#232)

### 📚 Documentation

- Amend constitution to v2.4.0 (comment and lint hygiene)
- Amend constitution to v2.5.0 (design rule is tool-neutral)

### ⚙️ Miscellaneous Tasks

- Trim agent guidance and readme, drop spec citations, fix clippy
- *(app)* Sync Cargo.lock with vizier-core dependencies
- Build flags and roles alone only on full runs, and keep caches under the limit
- Bump version to 0.17.0
## [0.17.0-rc.3] - 2026-12-04

### 🚀 Features

- *(channels)* Add a WhatsApp channel (#230)

### 🐛 Bug Fixes

- *(channels)* Keep telegram messages from waiting on the poll loop
- *(chat)* Say when an attachment is uploading and hold the send button

### ⚙️ Miscellaneous Tasks

- Bump version to 0.17.0-rc.3
## [0.17.0-rc.2] - 2026-11-29

### 🚀 Features

- *(triggers)* Start agent runs when something happens (#227)
- *(apps)* Agent-built apps on the rail (desktop) (#229)

### 🐛 Bug Fixes

- *(core)* Pack assets/media-prices.json into the published crate
- *(agents)* Live setup progress, catalogue media pickers and file tools (#225)

### ⚙️ Miscellaneous Tasks

- Bump version to 0.17.0-rc.2
## [0.17.0-rc.1] - 2026-11-28

### 🚀 Features

- *(providers)* Venice for chat, Venice and Together AI for image generation
- *(providers)* Venice reference images, with its safety filter off
- *(share)* Shared chat snapshots, interactive offline export, and access control (#201)
- *(usage)* Track and price image, speech, transcription and embedding calls (#217)
- Add a base_url setting for the server's public address
- Entity wiki links for artifacts, functions, skills, and tasks (spec 066) (#218)
- Work in any of the agent's own conversations with the session tools (spec 067) (#219)
- *(dream)* Call dream tools from execute_python like every other turn
- *(catalogue)* [**breaking**] Aggregate catalogue sources with provider price lists (spec 068) (#221)
- *(identity)* [**breaking**] Link Discord and Telegram accounts with /connect (#222)
- *(memory)* [**breaking**] Store agent memory in the database (#223)

### 🐛 Bug Fixes

- *(providers)* Send qwen-edit-uncensored to Venice's edit endpoint
- *(artifacts)* Give an attachment the artifact's extension when its name has none
- *(app)* Stop doubling /api/v1 on desktop downloads
- *(webui)* Give webui_create_conversation its webui category
- *(core)* Delete everything of an agent when it is deleted
- *(webui)* Keep a reply's prose out of an attached audio's transcript
- *(webui)* Read a pair of dollars in prose as prose, not as math
- *(webui)* Open the right page from entity wiki links
- *(webui)* List read_dream_journal under memory, as core now does
- *(artifacts)* Give a session copy of an artifact its type when the name has none

### 💼 Other

- [**breaking**] Drop the design and webui submodules
- Merge the design history into design/
- Merge the webui history into webui/
- Wire design/ and webui/ in as folders, and check them in CI
- *(landing)* Bump for the catalogue built from vizier's design/

### 📚 Documentation

- *(readme)* Add the Vizier logo to the header

### 🧪 Testing

- *(app)* Set base_url in the smoke test's settings patches
- *(core)* Remove unused imports left by the memory move (#224)

### ⚙️ Miscellaneous Tasks

- Cache the MinIO binary and retry its build
- *(webui)* Let an underscore mean a name the code means to discard
- Bump version to 0.17.0-rc.1
## [0.16.0] - 2026-11-21

### 🚀 Features

- [**breaking**] Consult other agents; remove Workspaces (#215)
- *(live-voice)* Live voice calls with kept audio (spec 055) (#216)
- *(tools)* A WebUI message reaches the open tab, and an agent can open a conversation

### 🐛 Bug Fixes

- *(core)* Mark an agent as deleting before closing its inbox
- *(core)* Package the ui-kit assets so vizier-core publishes

### 📚 Documentation

- Overhaul with server and desktop app editions, screenshots and experimental notes

### ⚙️ Miscellaneous Tasks

- *(webui)* Bump design and webui for the composer deck
- *(webui)* Bump design and webui for the composer deck tweaks
- *(webui)* Bump design and webui for the deck's glass header and live pill
- *(webui)* Bump design and webui for the deck's header, phone and colour fixes
- *(webui)* Bump design for the deck-style slash and @ menus
- Pin design and webui without the deck sheets' sort-order footer
- *(app)* Key the Rust cache by the runner image version
- Pin webui with commands and skills drawn as typed
- Bump version to 0.16.0
## [0.16.0-rc.3] - 2026-11-19

### 🚀 Features

- *(ui-pages)* [**breaking**] HTML generative UI as one built-in tool (spec 063) (#212)
- *(chat)* Prompt ruler — list a topic's prompts and read history back to one
- *(mcp)* Headers for remote MCP servers
- *(webui)* Plain-language activity trail rows

### 🐛 Bug Fixes

- *(chat)* Keep a full-screen interface inside the chat panel
- *(ci)* Give the Kubernetes smoke volume to the pod's user (#213)
- *(webui)* Composer wider than the messages on desktop too
- *(design)* Agent replies as wide as the activity trail
- *(session-files)* Keep both files when an arriving file's name is taken

### ⚙️ Miscellaneous Tasks

- *(webui)* Functions pages match Skills and Schedule, highlighted code
- *(webui)* Wrap long lines and number them in the function editor
- *(webui)* Bump design and webui for the trail icon spacing
- *(webui)* Bump webui for the subagent trail icon
- Bump version to 0.16.0-rc.3
## [0.16.0-rc.2] - 2026-11-15

### 🚀 Features

- *(core)* Fleet row ownership, fencing and lease-based recovery (#205)
- *(agents)* [**breaking**] Replace background jobs with detached scripts (#206)
- *(agents)* [**breaking**] Subagents as temporary workers (#207)
- *(agents)* [**breaking**] Stop recording recalled passages
- *(agents)* Prune old tool outputs from the model's view and add recall_history (#209)
- *(tools)* Let http_client save a download as a session file
- *(agents)* [**breaking**] Let agents save scripts as custom tools (#210)
- *(agents)* Steer a busy turn with a person's message (#211)

### 🐛 Bug Fixes

- *(dream)* Extract only the conversation since the last dream
- *(dream)* Show a cycle as running from the moment it starts
- *(app)* Allow https images in the desktop app's CSP
- *(webui)* Align the composer, cap markdown images, crop thumbnails from the top
- *(chat)* Keep client tools on the turn a question answer starts
- *(scheduler)* Fire a cron task that has never run

### ⚙️ Miscellaneous Tasks

- Build Linux binaries on ubuntu-24.04 to match the image's glibc (#208)
- Bump landing
- Bump design and webui (strip icons, subagents default tab, error after reload)
- Bump webui (intent on the running trail head)
- Bump design (house icon on the home tile)
- Bump version to 0.16.0-rc.2
- Bump version to 0.16.0-rc.2
## [0.16.0-rc.1] - 2026-11-13

### 🚀 Features

- *(office)* [**breaking**] Stop seeding the Office addon on new agents
- *(office)* [**breaking**] Stop seeding the Office addon on new agents (#195)
- *(image-gen)* Accept reference images for image-to-image (#200)
- Installable web app (PWA) and the phone shell (#199)

### 🐛 Bug Fixes

- *(workspace)* Make the mention rule state its cost and its way out
- *(discord)* Balance split tool-call code fences
- *(discord)* Preserve split fence languages
- *(discord)* Balance split tool-call code fences (#198)

### ⚙️ Miscellaneous Tasks

- *(submodules)* Pick up the trail spine and narration fixes
- *(submodules)* Drop the host-execution and install notices
- Bump version to 0.16.0-rc.1
## [0.15.1] - 2026-11-07

### 🚀 Features

- *(workspace)* Stop showing an agent's prose between rounds

### 🐛 Bug Fixes

- *(llm)* Replay truncated tool-call arguments as an object
- *(storage)* Save the workspace_shown migration without a byte-order mark
- *(agents)* Avoid model output panics
- *(agents)* Avoid model output panics (#194)
- *(chat)* Cap the activity trail's dots on mobile

### 🧪 Testing

- *(workspace)* Find a mid-turn entry through the agent's record, not the timeline
- *(llm)* Hold the environment lock while an unconfigured Bedrock SSE connection is refused

### ⚙️ Miscellaneous Tasks

- Bump landing to the launch video hero
- Bump landing to the launch video hero (#193)
- Bump webui to the voice capture worklet fix
- Build the language-server fixture before the managed storage tests
- Bump version to 0.15.1
## [0.15.0] - 2026-11-07

### 🚀 Features

- *(themes)* Add user color themes (#186)
- *(office)* Read, render and write PDF files in the Office addon (Phase 2) (#179)
- *(notifications)* Realtime inbox stream and a small notifications popup (#188)
- *(time)* [**breaking**] Run on one clock, the host's local timezone (#190)
- *(webui)* Collapse the sidebar to the rail, add the rail's agent menu, list only WebUI sessions
- *(channels)* Merge /tool_calls into /thinking on Discord and Telegram
- *(workspace)* [**breaking**] Add the Workspace channel and replace consult_agent and delegate_agent with mention_agent (#191)
- *(projects)* Language servers for project chats (#192)

### 🐛 Bug Fixes

- Prevent deleted tasks from firing (#185)
- Render task newline escapes (#189)
- *(just)* Mark the install-app recipe as unix only

### 📚 Documentation

- Amend constitution to v2.2.0 (design mockup medium not limited to FigCraft)

### ⚙️ Miscellaneous Tasks

- Bump design and webui to their develop tips
- Bump design and webui to their develop tips
- Merge master into develop
- Bump version to 0.15.0
## [0.15.0-rc.4] - 2026-11-05

### ⚙️ Miscellaneous Tasks

- Bump webui submodule (status panel width)
- Bump design and webui submodules (user avatar, message meta row)
- Bump design submodule (square settings avatars)
- Bump design and webui submodules (copy button, sending avatar seed)
- Bump version to 0.15.0-rc.4
## [0.15.0-rc.3] - 2026-11-05

### 🐛 Bug Fixes

- *(desktop)* Open target blank links externally (#155)

### ⚙️ Miscellaneous Tasks

- Bump version to 0.15.0-rc.3
## [0.15.0-rc.2] - 2026-11-04

### ⚙️ Miscellaneous Tasks

- Bump version to 0.15.0-rc.2
## [0.15.0-rc.1] - 2026-11-04

### 🚀 Features

- Add managed storage backends and migration
- Implementation progress
- Add pluggable PostgreSQL and S3 storage (#157)
- [**breaking**] rename vizier-core feature flags and make CI path-aware
- [**breaking**] rename vizier-core feature flags and make CI path-aware (#174)
- [**breaking**] [**breaking**] fleet role plumbing (--role, ServerRoleSet, role-* features) (#161)
- [**breaking**] fleet role plumbing (--role, ServerRoleSet, role-* features) (#161) (#175)
- Support Kubernetes deployments (#178)
- Add vizier-schema, the Fleet bus contract (#162)
- Add the in-process bus backend, leases and the conformance suite (#162)
- Add role contracts, a scripted peer and the role test harness (#162)
- [**breaking**] add the Fleet message bus and run the transport on it (#162) (#180)
- *(schema)* Add the per-agent command subject and the role contracts
- *(core)* Add the agent seam, split the host from the placement and publish the views
- *(core)* Claim a deferred client call on the stored row
- *(core)* Add the Fleet agent service seam (#163) (#181)
- *(bedrock)* Sign in through AWS SSO and choose inference profiles by ARN (#183)
- *(agents)* Per-request model override (#184)

### 🐛 Bug Fixes

- *(test)* Produce the over-cap stream with posix awk, not a bashism
- *(app)* Do not let the linux build trip -D warnings on the window binding
- Make managed storage CI reproducible
- Pass managed storage test credentials
- Wait for web access to stop on a fresh connection in the smoke test
- Port the Discord and Telegram reply streams to the bus (#162)
- Install the design submodule's dependencies before building the WebUI in the Kubernetes workflow
- Use a kind node image that exists in the Kubernetes workflow
- *(core)* Drop the unused import the host test carried
- *(ci)* Bump vizier-schema's version requirement in the release

### 🚜 Refactor

- Run storage over a backend-neutral SQL connection
- [**breaking**] make trace context and the client binding serialisable (#162)
- [**breaking**] run the request path on the bus (#162)
- [**breaking**] send commands over the bus (#162)
- [**breaking**] send file commands over the bus (#162)
- [**breaking**] carry session and integration events on the bus (#162)

### 📚 Documentation

- Add specification
- Add implementation plan
- Add tasks
- Add project constitution
- Add specification
- Add implementation plan
- Add tasks
- Add specification
- Add implementation plan
- Ship the bus as one pull request, one commit per slice
- Add tasks
- Add the bus contract page and the vizier-schema layering policy (#162)
- Add specification
- Add implementation plan
- Correct the claim migration and the single-node publication rules
- Add tasks
- Record the agent seam in the bus contract, the audit and the map
- Record the dummyplug turn that ran on this branch
- Renumber the Fleet specs to the sequential feature counter

### 🧪 Testing

- Exercise managed storage backends in CI
- Await integration changes instead of reading them synchronously (#162)
- Cover the agent seam, the host and the published views

### ⚙️ Miscellaneous Tasks

- Merge latest develop
- Save progress before implementation
- Refuse a gateway-side read of a running agent's state
- Bump design and webui submodules (status strip)
- Bump design and webui submodules (model override picker)
- Bump webui submodule (quiet model trigger)
- Bump version to 0.15.0-rc.1
## [0.14.1] - 2026-11-01

### 🚀 Features

- *(ui)* Pin the composer with its controls in the tool row
- *(ui)* Reorder the composer's tool row
- *(ui)* End the composer's left group with the context ring

### 🐛 Bug Fixes

- *(app)* Stop the Windows release opening a console window

### 📚 Documentation

- Add a contributing guide and a code of conduct

### ⚙️ Miscellaneous Tasks

- Bump version to 0.14.1
## [0.14.0] - 2026-11-01

### 🚀 Features

- *(ui)* Rotate the side chat's thinking line, dots after the line
- *(questions)* Add the questions category and per-turn tool availability (042)
- *(questions)* Model the question set and the ask service (042)
- *(questions)* Ask_question, the turn-ending question loop (042)
- *(questions)* Ask_sensitive_input and the channel controls (042)
- *(questions)* The WebUI card, the masked dialog and the docs (042)
- *(questions)* Bump webui for the question card and dialog (042)
- *(questions)* Finish asking the person: answers that run, channels that compile, guarantees that hold (042)
- *(questions)* Agents can ask the person structured questions and for sensitive input (042) (#142)
- *(projects)* Order project sessions by creation, not activity
- Mermaid, LaTeX, code highlighting and wrapping; client_context
- Emerald selection; composer keeps its bottom band with the mode switch on the right
- Add the reserved identity address and memory size limits (043)
- Make identity a memory, guard the reserved bundle, cap memory size (043)
- Classify dream changes by bundle membership and count identity changes (043)
- Remove the identity tools and point every surface at the memory address (043)
- Make the deprecated core API a projection over the identity memory (043)
- Guard stale memory saves and point the agent template at Core-as-memory (043)
- Unify core and memory — identity is the memory document core/soul (043) (#154)

### 🐛 Bug Fixes

- Draw code fences as their source text
- Address server files for the desktop window
- *(ci)* Verify the Windows payload, not the NSIS bootstrap
- *(ui)* Pin the webui that keeps a cancelled turn's trail in place
- *(ci)* Give create-release a checkout and make the release idempotent
- *(projects)* Hand git plain paths, not Windows verbatim ones
- *(attachments)* Name a person's uploads on the model's message
- Seed the identity for agents without an indexer (043)
- Keep a pre-reservation document in a legacy core bundle maintainable (043)
- *(agents)* Publish the entries a reset and a direct answer save
- *(agents)* Publish the entries a reset and a direct answer save (#144)

### 📚 Documentation

- Add specification for asking the person (042)
- Add plan, research and design artifacts for asking the person (042)
- Add dependency-ordered tasks for asking the person (042)
- *(questions)* Close the remaining 042 tasks on the owner's word
- *(design)* Record TextField's addon in the D12 inventory row
- Add specification for unifying core and memory (043)
- Keep the dead documents router in 043 scope and sequence the docs sweep
- Remove the dedicated core page and keep Core as the only product term
- Classify identity changes by bundle membership and drop the fixed prompt slot
- Deprecate the core API instead of removing it
- Add implementation plan for unifying core and memory (043)
- Add tasks for unifying core and memory (043)
- Sweep the copy that still says identity is a CORE.md file (043)
- Record what shipped against the task list (043)

### 🧪 Testing

- Cover the import-into-core refusal and the permitted export (043)

### ⚙️ Miscellaneous Tasks

- Set the updater public key
- Set the updater public key (#141)
- Bump version to 0.14.0-rc.3
- Bump version to 0.14.0-rc.3
- Bump version to 0.14.0-rc.3
- Bump version to 0.14.0-rc.3
- Bump webui and design for markdown breaks and the slash menu
- *(questions)* Bump webui for the in-field reveal eye (042)
- Bump design and webui for the MiddleTruncate class fix
- Remove the unreachable documents router (SOUL/IDENTITY/HEARTBEAT)
- Drop an unneeded `mut` the CI lint set rejects (043)
- Bump version to 0.14.0
## [0.14.0-rc.2] - 2026-10-31

### 🚀 Features

- Add the desktop app edition (#133)
- Implementation progress
- Implementation progress
- Addons as apps, per-dimension memory index and narrow-window layout
- Add projects mode foundation
- Add a topic rename endpoint and bump design and webui
- Projects mode (#139)
- Implementation progress
- Add project coding workspace to the webui (spec 041)
- Refine the project coding workspace UI (spec 041)
- Add project skills to project chats (spec 041)
- Project coding workspace enhancement (#140)
- Floating diff dialog for project changes

### 🐛 Bug Fixes

- Start the WebUI dev server from just app-dev
- Correct provider connection listings (#135)
- Answer /btw outside the session queue
- Delete a session's messages when the session is deleted

### 📚 Documentation

- Add specification
- Add implementation plan
- Add implementation plan
- Add tasks
- Add specification
- Scope projects to one agent
- Add implementation plan
- Add tasks
- Add specification
- Include project chats in the dream cycle in spec 041
- Add implementation plan
- Let subagent pieces inherit a project chat's coding tools in spec 041
- Add tasks
- Tell the agent its project mode per message, not in the system prompt (spec 041)
- Record the spec 041 implementation status

### ⚡ Performance

- Keep focused tests incremental

### ⚙️ Miscellaneous Tasks

- Bump webui to the commit that landed on master (#134)
- Bump design for the memory graph's free layout
- Bump design and webui for the settings refinement
- Add desktop app icons and refresh Tauri config
- Bump webui to the merged asset scheme fix
- Remove the submodule PR cascade workflow
- Bump webui
- Bump webui
- Bump design and webui to their merged master
- Bump design and webui pins for the plan/build switch
- Bump version to 0.14.0-rc.2
## [0.14.0-rc.1] - 2026-10-30

### 🚀 Features

- *(office)* Read Word and Excel files with the Office addon (US1)
- *(office)* Write Word and Excel files from Markdown and sheets (US2)
- *(office)* Complete US3 seeding, US5 single reader, and documentation
- *(office)* [**breaking**] Calculate formulas for office_xlsx_read_as_csv
- Bump design and webui for the new shell
- Bump design and webui for card side panels
- Bump webui for the side panel fixes
- Bump webui for the wider side panels
- Bump design for the bigger rail and inset
- Bump design and webui for the agent card description
- Bump design and webui for the wider sidebar
- Bump design for the rail divider
- Bump design and webui for the inline session list
- Bump design and webui for the reorderable rail
- Bump webui for Show more
- Bump design and webui for session search
- Bump design for the even shell spacing
- Bump design and webui for agent pictures and the breathing dot
- Bump design for the pulsing live dot
- Bump design for the steady live dot
- Bump design and webui for delete conversation and the Vizier logo
- Bump design for the rail status dot
- Bump design for the agent card status dot
- Bump design and webui after merging their master
- Bump design and webui; document the popup dismissal convention
- Bump design and webui for the docked notifications panel
- Bump design and webui for the Schedule page; document it
- Bump design and webui for the New item in the agent sidebar
- Add /btw ephemeral side chat

### 🐛 Bug Fixes

- *(office)* Drop XML-forbidden control characters from Word output
- *(office)* Calibri and cell padding in generated Word files
- Bump webui for reaction undo and a steady memory explorer
- Bump design for the memory graph background
- Bump design for the agent card without its status dot

### 💼 Other

- Bump design for 8x8 sigils

### 🚜 Refactor

- Use a plain string key instead of PersonKey
- Extract vizier-core and split the workspace (#131)

### 📚 Documentation

- Renumber office-addon spec from 030 to 032
- Address PR review on office addon spec
- Sync office addon plan, quickstart and success criteria
- Point office addon e2e at the standalone dummyplug server
- Add office_xlsx_read_as_csv to the office addon spec
- Sync office addon plan with the CSV tool and formula engine
- Regenerate office addon tasks for the CSV tool
- Renumber office-addon spec from 032 to 034
- Dummyplug is already on this branch after merging master
- Update scale/scope and fixture paths in office addon documentation
- *(office)* Record why the static musl build (T050) cannot pass yet
- *(office)* Align the spec set with the code after the release-gate checklist
- *(office)* Renumber the spec to 035 and bring tasks.md up to date
- *(office)* Renumber the spec to 036
- *(office)* Document calculated formulas, the upgrade and the test fixtures
- *(spec)* Address /speckit-analyze findings for 033-btw-side-chat
- *(spec)* Define /btw as one aside with follow-ups, discarded at the end
- *(spec)* Make /btw public on Discord and limit asides by characters
- *(spec)* Update 033 tasks for public Discord asides and the character budget
- Document /btw and add a screenshot of the floating window
- The WebUI /btw window is throwaway, and drop the screenshot
- Amend constitution to v1.3.0 (matching submodule branches, conventional PR titles)

### 🧪 Testing

- *(office)* Cover the addon toggle and seeding, reconcile the contract
- *(office)* Toggling the addon through the service publishes a change
- *(office)* Read golden files made by other tools
- *(office)* Keep the test fixtures in a dedicated root folder
- *(office)* Add the script that writes the fixtures

### ⚙️ Miscellaneous Tasks

- *(office)* Drop the fixture generator script from the repository
- Update Cargo.lock for 0.13.5
- Add just checkout, status, pull, test, lint, typecheck, check and openapi
- Add just push, commit, branch-rm and worktree recipes; checkout creates missing branches
- Align CLAUDE.md, webui pin and Spec Kit pointer with the merged branch
- Bump webui and dummyplug pins
- Bump version to 0.14.0-rc.1
## [0.13.5] - 2026-10-29

### 🚀 Features

- Add permanent artifacts and explicit session-file clearing

### ⚙️ Miscellaneous Tasks

- Bump version to 0.13.5
- Pin webui to the rebased artifacts commit
- Bump version to 0.13.5
## [0.13.4] - 2026-10-28

### 🚀 Features

- *(cli)* Drop the provider and storage questions from onboard
- Replace sherpa-onnx with whisper-rs and any-tts (#107)

### ⚙️ Miscellaneous Tasks

- Bump design and webui
- Bump design and webui
- Bump webui for notification sound and toast position
- Bump webui for chat details panel under the header
- Bump webui for toast position
- Bump version to 0.13.4
## [0.13.3] - 2026-10-27

### 🚀 Features

- Add the landing website submodule and release deploy
- Run dummyplug through standalone HTTP server
- *(storage)* Encrypt secrets at rest with a workspace key

### 🐛 Bug Fixes

- *(ci)* Push the release bump with a bypass-capable token

### 📚 Documentation

- Publish the design Storybook at www.vizier.rs/design
- Specify standalone dummyplug test server
- Keep dummyplug stateless and move test controls to harness
- Specify Node.js for standalone dummyplug server
- Align dummyplug tasks with Node.js plan
- Add local dummyplug testing guide
- Record the encrypted-storage migration in the #82 inventory
- Enumerate the credential surfaces covered by encrypted storage
- Restrict encryption to secret fields and keep non-secret settings readable

### 🧪 Testing

- Fix dummyplug retry scenario accounting

### ⚙️ Miscellaneous Tasks

- Add impeccable to development tools
- Redeploy the website when the design pin changes
- Sync Cargo.lock with 0.13.2
- Bump landing for the refreshed site and wordmark
- Pin landing to its master branch
- Pin dummyplug branch with master merge
- Pin dummyplug without workflow
- Bump dummyplug testing guide
- Pin full Node dummyplug server
- Bump version to 0.13.3
## [0.13.2] - 2026-10-25

### 🚀 Features

- Link submodule PRs and merge them bottom-up with /cascade-merge
- Per-agent secrets with script-only retrieval, redaction and a WebUI page (#96)
- OpenRouter as a media provider (STT, TTS, images) with model discovery (#99)
- *(secrets)* Page and search the secrets table
- Persist a notification inbox and retire the overview feed
- Notify a person when their WebUI chat turn replies
- Announce new notifications with a toast and simplify the row

### 🐛 Bug Fixes

- *(ci)* Name the repository when resolving the cascade's PR (#97)
- Agent tools form, collapsed sidebar and context ring (design + webui bump) (#98)
- Decode every concatenated MP3 stream in a spoken reply
- Keep a single notification bell on the phone layout

### 🚜 Refactor

- Move the notification bell into the page header

### 📚 Documentation

- Record the header bell in the 029 spec, plan and UI contract
- The bell is a header control; the phone menu opens from the left
- Eye read state, on-screen auto-read, collapsed details and outside-click close
- Unread notifications carry an emerald card outline
- Toasts stack top-right under the header

### ⚙️ Miscellaneous Tasks

- Sync design and webui to their master branches, bump lockfile to 0.13.1
- Bump design and webui for the usage chart
- Bump webui for recalled memory ordering
- Bump version to 0.13.2
## [0.13.1] - 2026-10-24

### 🚀 Features

- Add show_discord_chats/show_telegram_chats permissions, fix dream provider display

### ⚙️ Miscellaneous Tasks

- Bump version to 0.13.1
## [0.13.0] - 2026-10-24

### 🚀 Features

- Record turn steps as they happen and push them to watchers
- Journal durable requests and track each turn's row
- Resume turns that were running when vizier went down
- Resume turns across agent updates and mark resumed replies
- Abort drops journaled turns; test handover re-send order
- Recover background jobs backed by pending turns
- Recover task runs backed by pending turns
- Durable-turns e2e script and docs
- Add opt-in paging model for list endpoints
- Foundation for the WebUI rewrite (shell, routes, paging)
- Recall history entries, session file frames and listing, Range downloads, agent restart
- Chat for the WebUI rewrite (US1) and pins
- Paging on agents, tasks, skills and bundles; CORE and skill stale-save checks; dream nights and cycles with change attribution
- US3 day-to-day pages, task is_active, and pins
- US4 MCP listing paging; pin design and webui
- US5 public status, paged users/roles/api keys, key prefix; pin webui
- US6 overview, feed and conversations APIs, visit tracking, seed script; pin design and webui
- US7 pins
- Agent health reports live while a turn runs; pin design and webui
- Motion across the WebUI; pin design and webui
- Split paralel_subtasks into parallel_subagents and background_subagents [**breaking**]
- Title a session from its first request and push the title live
- Ends_turn flag makes a successful tool call the turn's final answer
- [**breaking**] Generative UI replaces render_interactive_ui

### 🐛 Bug Fixes

- Pin webui for the calmer screen changes
- Dialogs, modals and slide-overs had no size; pin design and webui
- Deploy the book from master, the default branch
- Keep a person's attachments on the saved request so they show after reload
- Bump design, sigil module name collided with Sigil.tsx on macOS

### 📚 Documentation

- Adopt new tagline "A digital steward for Your Majesty"
- Make storybook the design source of truth, drop figcraft integration
- Mark the Picker task done
- Record the quickstart checks for the design library
- Spec 024 covers home activity dots and dream timeline
- Spec 024 covers chat turn internals (recalled memory, session files, context ring)

### ⚙️ Miscellaneous Tasks

- Add design library submodule
- Bump design library
- Bump design library
- Move the old WebUI to legacy/ and add the webui submodule
- Build, CI and docs use the webui and design submodules; legacy/ is reference only
- Pin design
- Pin design and webui for the rewrite; role lookup, docs for the new endpoints
- Tasks: T059 walked
- Tasks: T137 done (#82 updated)
- Pin design and webui
- Pin design and webui
- Remove legacy webui
- Pin design and webui
- Bump design and webui for the live trail head
- Bump design and webui for generative UI
- Bump webui for logic runner and surfaces
- Bump webui for links and media
- Bump webui
- Bump webui
- Bump webui
- Bump webui
- Bump version to 0.13.0
- Bump version to 0.13.0
## [0.13.0-rc.5] - 2026-10-18

### 🚀 Features

- Deferrable client tools and page controls for interactive pages
- Themed style kit and built-in interactive-ui skill for interactive pages
- Nudge agents to check skills before multi-step work
- Editorial register and typography recipe for the interactive-ui skill
- Scratchpad tools for temporary per-conversation notes
- Show agent build and model download progress in the WebUI
- Tools to get a session file's path and load a path as a session file
- Highlight an invoked skill in the WebUI chat

### 🐛 Bug Fixes

- Point agents at the scratchpad for pages built in chunks
- Let update_skill and delete_skill reach the agent's own skills

### 📚 Documentation

- Place interactive pages in the reply bubble as soon as they render
- Let interactive pages save their own state
- Plan client tools (019)
- Break client tools (019) into tasks
- Spec for scratchpad tools (020)
- Scratchpad spec — durable storage, dream access
- Plan for scratchpad tools (020)
- Tasks for scratchpad tools (020)

### ⚙️ Miscellaneous Tasks

- Bump version to 0.13.0-rc.4
- Bump version to 0.13.0-rc.5
## [0.13.0-rc.3] - 2026-10-16

### 🚀 Features

- Run Jaeger alongside vizier in the sample compose file and pass VIZIER_JWT_SECRET through [**breaking**]

### 🐛 Bug Fixes

- Tell agents their reply is delivered automatically, not through the send_message tools

### ⚙️ Miscellaneous Tasks

- Bump version to 0.13.0-rc.3
## [0.13.0-rc.2] - 2026-10-16

### 🚀 Features

- Install.sh accepts --version and --install-dir flags
- Export OpenTelemetry traces and metrics following the GenAI conventions
- [**breaking**] Count every model call and rebuild the usage page on cost, activity and model [**breaking**]
- Show Discord and Telegram conversations by server, channel and topic name on the usage page
- Teach agents to split large tasks and keep memories to one topic

### 🐛 Bug Fixes

- One scrollbar, truncated long names and topic titles on the usage page
- Tell the aborted turn's own channel when /abort comes from Discord or Telegram

### 📚 Documentation

- Document OpenTelemetry export, spans, attributes and the Jaeger setup

### ⚙️ Miscellaneous Tasks

- Bump version to 0.13.0-rc.2
## [0.13.0-rc.1] - 2026-10-16

### 🚀 Features

- [**breaking**] Code mode by default, tool categories, <server>_<tool> MCP names [**breaking**]
- Tell agents the Vizier version they run on
- Add the src/llm provider layer and catalogue data model
- Add media and embedding clients on the llm transport, pinned by rig fixtures
- Add the catalogue handle, built-in providers, seed loading and model resolution
- [**breaking**] Replace rig with the in-tree provider layer [**breaking**]
- Agents use catalogue limits and handle images by capability
- Catalogue read API, logos, SQLite cache and lazy conditional refresh
- Custom providers API, full providers API, and estimated cost in usage
- Catalogue-driven provider and model pickers, providers settings, cost in usage
- 016 bots belong to their agent; Channels page as one row per platform [**breaking**]
- 017 agents manage their own integrations; integrations are per-agent [**breaking**]

### 🐛 Bug Fixes

- [**breaking**] Name sandbox catalogue entries by "name", not "function"
- Dream journal listing without a limit, stale dream tool names
- Pin fastembed 4.9.1 and sherpa-onnx 1.13.3 so release builds pass
- Keep the WebUI chat consistent across page changes
- Discord treats a typed /abort as the abort command

### 💼 Other

- Begin the 015 cutover from rig to src/llm (does not compile yet)

### 🚜 Refactor

- One agent form for create and edit
- Drop subtitles from integrations page headers
- Drop the redundant bot name from Channels rows

### 📚 Documentation

- Spec 014 code mode by default, tool categories, simpler MCP tool names
- Plan 014 code mode by default, tool categories, simpler MCP tool names
- Tasks 014 code mode by default, tool categories, simpler MCP tool names
- Spec 015 catalogue-driven providers, custom providers, simpler agent form
- Plan 015 removes rig in one cutover after building the provider layer
- Plan 015 simplifies the provider layer instead of porting rig's API
- Spec/plan 015 lazy catalogue refresh cached in SQLite, seeded at build time
- Plan 015 fetches the catalogue seed once per release
- Record 015 implementation deviations and golden differences
- Catalogue-driven providers, custom providers and catalogue settings
- 015 end-to-end results and PR description
- Record the live provider check
- 016 retire agents:mcp_config in favour of integration permissions
- 016 scope Integrations to the selected agent; add Misc › Config
- 016 rename Services to Addons, app-store catalogue, Usage under Misc
- 016 keep MCP tool names, namespace addon tools (brave_search_*)
- 016 drop the upgrade migration

### 🧪 Testing

- Record golden fixtures from rig 0.39 and check every dialect against them
- Run the 015 upgrade and retry quickstart checks end to end
- Live-provider smoke tests per dialect; clippy fixes in the providers API

### ⚙️ Miscellaneous Tasks

- Cargo update to latest semver-compatible versions
- Upgrade dirs, strum, nanoid, base64, sha2, argon2, jsonwebtoken, tower-http, rusqlite, croner, indicatif, termimad, bzip2, zip, similar, calamine, pdf-extract, symphonia, bollard, tungstenite, text-splitter
- Upgrade utoipa 6, teloxide 0.17, fastembed 7
- Upgrade rig-core 0.39, rmcp 3
- Upgrade monty to 1.0.0
- Enable speckit auto-commit hooks
- Bump version to 0.12.1
- Add model catalogue seed
- Embed the catalogue seed at build time and add the stub LLM fixture
- Bump version to 0.13.0-rc.1
## [0.12.0] - 2026-10-14

### 🐛 Bug Fixes

- Seal unanswered tool calls on failed turns
- Queue handovers instead of dropping pending messages
- Release the session when a turn panics
- Derive session detail from storage instead of an in-memory count
- Keep an agent working when one of its MCP servers fails
- Retry transient provider failures and enforce prompt_timeout inside a completion
- Supervise agents so they restart, and build before swapping on update
- Return agent errors from the chat endpoint instead of waiting them out
- Hand a timed-out tool call back to the model instead of ending the turn
- Let a turn degrade when an optional step fails
- Checkpoint only once a reply's tool calls have their results
- Supervise channel readers and subsystems, stop turns with their agent
- Answer with what the turn has when thinking_depth is reached
- Re-download sherpa-onnx libs on cached release builds, allow retrying a release
- Clear cached sherpa-onnx prebuilt dir before release builds

### ⚙️ Miscellaneous Tasks

- Remove twilight client construction test
- Bump version to 0.12.0
- Bump version to 0.12.0
- Bump version to 0.12.0
## [0.12.0-rc.4] - 2026-10-09

### 🚀 Features

- [**breaking**] background subagent jobs with report-back and cancel
- Reaction awareness across webui, discord and telegram

### 🐛 Bug Fixes

- Post background-woken replies to discord and telegram

### 📚 Documentation

- Add spec and plan for background subagent results
- Add task list for background subagent results
- Add spec for reaction awareness
- Add plan for reaction awareness
- Add task list for reaction awareness

### ⚙️ Miscellaneous Tasks

- Bump version to 0.12.0-rc.4
## [0.12.0-rc.3] - 2026-10-05

### 🐛 Bug Fixes

- Keep discord typing alive for the whole turn and render mentions

### ⚙️ Miscellaneous Tasks

- Bump version to 0.12.0-rc.3
## [0.12.0-rc.2] - 2026-10-05

### 🚀 Features

- Version history for CORE.md and memories
- Add dummyplug offline test provider
- Dummyplug tool listing, sample requests, and tool calls
- Python sandbox and code mode (programmatic tool calling)
- Passage-level memory retrieval [**breaking**]
- [**breaking**] Keep reasoning and tool activity attached to the turn that produced it
- [**breaking**] Give each task firing its own conversation
- [**breaking**] Rename the Task request content variant to Unattended
- [**breaking**] Replace a task's free-text user with a requester
- Record and surface task run results

### 🐛 Bug Fixes

- Use rustls for twilight to unblock x86_64 macOS cross-build

### 🚜 Refactor

- Share one frontmatter parser across utils and memory storage

### 📚 Documentation

- *(spec)* Add memory version history spec, plan, and tasks
- *(spec)* Add dummyplug test provider spec, plan, and tasks
- Document the dummyplug test provider
- Amend constitution to v1.2.0 (dummyplug end-to-end verification gate)
- *(spec)* Add python sandbox & code mode (programmatic tool calling) spec
- *(spec)* Add plan, research, contracts and tasks for python sandbox & code mode
- Align 007 spec artifacts with constitution v1.2.0 and analysis fixes
- *(spec)* Add spec for semantic chunking of memories
- *(spec)* Add plan, research, contracts and tasks for memory chunking
- *(spec)* Add spec for webui reasoning and tool activity display
- *(spec)* Add plan, research, contracts and tasks for webui reasoning display
- *(spec)* Add spec for task results, requester and run reports
- *(spec)* Fold unattended-run framing into the task results spec
- *(spec)* Add plan, research, contracts and quickstart for task run results
- *(spec)* Add tasks for task run results, requester and framing
- *(spec)* Mark the task-run-results tasks complete

### ⚡ Performance

- Make agent prompts cacheable across requests
- Shrink what an execute_python report costs the model

### ⚙️ Miscellaneous Tasks

- Drop per-write and per-document passage logging
- Bump version to 0.12.0-rc.1
- Bump version to 0.12.0-rc.2
## [0.11.0] - 2026-09-13

### 🚀 Features

- Simplify agent core documents
- Show all memory by default
- Add opencode provider
- Open knowledge format base memory (#17)
- Add discord guild, channel, and member info tools

### 🐛 Bug Fixes

- *(ci)* Bump vizier-derive dependency requirement on release

### 🚜 Refactor

- Replace skill activation gating with uniform tool access + recommendation

### 📚 Documentation

- Add CLAUDE.md and symlink AGENTS.md to it, refresh README
- Track Spec Kit tooling and ratify project constitution v1.0.0
- Rewrite documentation to match current code

### ⚙️ Miscellaneous Tasks

- Bump version to 0.11.0-rc.1
- Bump version to 0.11.0
## [0.10.11] - 2026-07-02

### 🚀 Features

- Optimize memory explorer

### ⚙️ Miscellaneous Tasks

- Bump version to 0.10.11
## [0.10.10] - 2026-07-02

### 🐛 Bug Fixes

- Token eating dreaming checkpointing

### ⚙️ Miscellaneous Tasks

- Bump version to 0.10.10
## [0.10.9] - 2026-06-27

### 🚀 Features

- Add openai compatible custom provider
- Implement abort on checkpoint
- Auto-checkpoint on dreaming
- Add checkpoint feedback

### 💼 Other

- Tweak read count weight

### ⚙️ Miscellaneous Tasks

- Bump version to 0.10.9
## [0.10.8] - 2026-06-20

### 🚀 Features

- Strict memory deletion
- Implement poplarity-based memory score factor

### ⚙️ Miscellaneous Tasks

- Bump version to 0.10.8
## [0.10.7] - 2026-06-20

### 🚀 Features

- Granular thinking toggle
- Reimplement kokoro tts
- Implement whisper transcriber

### 🐛 Bug Fixes

- Kokoro model intermittent download issue

### ⚙️ Miscellaneous Tasks

- Bump version to 0.10.7
## [0.10.6] - 2026-06-19

### 🚀 Features

- Attach as default run mode
- Append to history when using send message tool
- Add memory reranking

### 🐛 Bug Fixes

- Remove unstable providers
- Duplicate discord handler
- Remove duplicate title

### 💼 Other

- Single image docker registy
- Fix docker build
- Add dockerhub image
- Integrate docker publish to main workflow
- Bundle essential runtime for docker image

### 🚜 Refactor

- Change agent channel ownership

### ⚙️ Miscellaneous Tasks

- Bump version to 0.10.5
- Bump version to 0.10.6
## [0.10.4] - 2026-06-16

### 🐛 Bug Fixes

- Running in docker failed

### ⚙️ Miscellaneous Tasks

- Bump version to 0.10.4
## [0.10.3] - 2026-06-16

### 🚀 Features

- Implement config-less run
- Add sample docker-compose

### 💼 Other

- Set default to sqlite

### ⚙️ Miscellaneous Tasks

- Bump version to 0.10.3
## [0.10.2] - 2026-06-16

### ⚙️ Miscellaneous Tasks

- Bump version to 0.10.2
## [0.10.1] - 2026-06-16

### 🚀 Features

- Adjust prompt and core document
- Implement rest api chat
- Implement vision model tool
- Add image gen tools
- Implement various providers
- Memory with attachments
- Add context window stats
- Persistant error context
- Add pdf export
- Implement checkpoint system
- Add lobotomy and checkpoint command
- Implement kokoro tts
- Add additional tool call formating
- Replace surreal in favor of sqlite

### 🐛 Bug Fixes

- Image in context halucination
- Agent not aware of memory attachemnts
- Add additional headers to webfetch
- Queue indicator
- Align checkbox
- Checkpoint not shown
- Agent spawning blocking
- Thought rendering in discord/telegram
- Silent read and sqlite missing history

### 💼 Other

- Adjust defaults
- Add vizier-derive publish step

### 🚜 Refactor

- Separate image read
- Uniformised api key resolver
- Move embedding and indexing to per agent basis
- Rename embedding config
- Add MarkdownDoc helper
- Save tool calls to history
- Save history as plain json
- Exclude assistant message
- Uniformize logging
- Remove ptc

### ⚙️ Miscellaneous Tasks

- Bump version to 0.10.0
- Bump version to 0.10.1
## [0.10.0-rc.3] - 2026-06-10

### 🚀 Features

- Implement stt models
- Implement audio message
- Implement auto-tts mode

### 🚜 Refactor

- Rename context files to session files
- Adjust prompt
- Change audio models target directory

### ⚙️ Miscellaneous Tasks

- Bump version to 0.10.0-rc.3
## [0.10.0-rc.2] - 2026-06-08

### 🐛 Bug Fixes

- Cant create a new agent without tts

### ⚙️ Miscellaneous Tasks

- Bump version to 0.10.0-rc.2
## [0.10.0-rc.1] - 2026-06-07

### 🚀 Features

- Implement mistralrs provider
- Implement context file system
- Integrate context file
- Implement send_attachment tools
- Handle send_attachment in discord/telegram
- Implement tts tools
- Additional file preview
- Implement piper tts provider
- Implement kitten model

### 🐛 Bug Fixes

- Pdf and image not read properly

### 🚜 Refactor

- Optimize system prompt

### ⚙️ Miscellaneous Tasks

- Bump version to 0.10.0-rc.1
## [0.9.2] - 2026-06-07

### 🚀 Features

- Uploaded file load too long in webui

### 🐛 Bug Fixes

- Various channel fixes

### ⚙️ Miscellaneous Tasks

- Bump version to 0.9.2
## [0.9.1] - 2026-06-06

### 🚀 Features

- Add agent checkhealth features

### 🐛 Bug Fixes

- Missing thinking state on first message
- Intermittent quick chat not sent

### ⚙️ Miscellaneous Tasks

- Bump version to 0.9.1
## [0.9.0] - 2026-06-06

### 🚀 Features

- Adjust memory graph visual
- Implement slide over layout for content details
- Minor webui bugs
- Add title
- Move mcp and shell config to per-agent basis
- Implement reaction feedback in webui
- Emoji filter
- Add general homepage
- Add quickchat home
- Change session_detail creation and titling
- Overhaul dream behaviour (#15)

### 🐛 Bug Fixes

- Missing chat from quick chat
- Missing thinking state on webui
- Thinking too persisted when should not

### ⚙️ Miscellaneous Tasks

- Bump version to 0.9.0
## [0.9.0-rc.1] - 2026-06-04

### 🚀 Features

- Add missing migrations
- Implement graph memory view
- Add message when running server in background
- Rewrite and improve agent transport layer

### 🐛 Bug Fixes

- Broken links

### 💼 Other

- Remove shared_document features in favor of global memory

### ⚙️ Miscellaneous Tasks

- Bump version to 0.9.0-rc.1
## [0.8.3] - 2026-06-03

### 🐛 Bug Fixes

- Optimize blocking in websocket

### ⚙️ Miscellaneous Tasks

- Bump version to 0.8.3
## [0.8.2] - 2026-06-02

### 🚀 Features

- Add configurable thread worker

### ⚙️ Miscellaneous Tasks

- Bump version to 0.8.2
## [0.8.1] - 2026-06-02

### 🐛 Bug Fixes

- Run error when using surreal
- Https api not working

### ⚙️ Miscellaneous Tasks

- Bump version to 0.8.1
## [0.8.0] - 2026-06-02

### 🚀 Features

- Implement skill system
- Implement llama cpp support (#14)
- Add skill-maker skill
- Fix wrong skill category
- Implement user and RBAC
- Allow agent to create skills with resouces
- Add agent sharing functionality
- Add user profile settings
- Add agent memory visibility

### 📚 Documentation

- Update docs with skills

### ⚙️ Miscellaneous Tasks

- Bump version to 0.8.0
## [0.7.0] - 2026-05-31

### 🚀 Features

- Add daemonize run mode (#11)
- Implement new unified sidebar layout (#12)
- Implement runtime agent configuration
- Move some config to runtime
- Move mcp and shell config to runtime
- Bump rig and add xiaomi provider
- Add missing fields and standardized icon
- Enhance input style and UX
- Add glass effect to input
- Implement wyiwyg input in chat
- Standardize markdown editor
- Rearrange tools
- Refine sidebar behaviour
- Enhance upload process and add custom avatar upload
- Add placholder and thinking word variations
- Update onboarding command
- Add abort and message queue logic
- Enhanced scroll to bottom behaviour
- Presistant selected agent and topic
- Auto reconcile channel update
- Adjust tooltip description

### 🐛 Bug Fixes

- Input now properly apply modifier
- Glassmorphism on input
- Cropped scroll fix

### 💼 Other

- Minor design enhancement

### 📚 Documentation

- Add AGENTS.md
- Update docs

### ⚙️ Miscellaneous Tasks

- Bump version to 0.7.0
## [0.5.5] - 2026-05-02

### 🐛 Bug Fixes

- Crash when model halucinating mcp function_name

### ⚙️ Miscellaneous Tasks

- Bump version to 0.5.5
## [0.5.4] - 2026-04-28

### 🚀 Features

- Add additional context around time
- Allow tools to have attachment

### 💼 Other

- Optimize tools description

### 🚜 Refactor

- Remove unused import

### ⚙️ Miscellaneous Tasks

- Missing amd64 docker version
- Bump version to 0.5.4
## [0.5.3] - 2026-04-25

### 🐛 Bug Fixes

- Enable overflow on recv

### 💼 Other

- Fix docker build
- Fix docker build
- Fix docker build
- Fix docker build
- Change docker image base to ubuntu

### ⚙️ Miscellaneous Tasks

- Bump version to 0.5.3
## [0.5.2] - 2026-04-24

### 🚀 Features

- Adjust default system prompt

### 🐛 Bug Fixes

- Enable transport overflow

### 💼 Other

- Fix docker publish

### ⚙️ Miscellaneous Tasks

- Bump version to 0.5.2
## [0.5.1] - 2026-04-23

### 🚀 Features

- Implement memory auto-retrieval
- Emphasize slug on auto-retrieval
- Reenable ptc

### 🐛 Bug Fixes

- Enhance error messages and improve PATH setup in install script (#10)

### ⚙️ Miscellaneous Tasks

- Update workflow
- Bump version to 0.5.1
## [0.5.0] - 2026-04-21

### 🚀 Features

- Implement basic png attachment
- Saved attachments to storage
- Implement attachment for telegram channel
- Implement upload/download api
- Implement attachment on webui

### 🐛 Bug Fixes

- Llm unable to parse local url
- Docker deployment

### 🚜 Refactor

- Schema structure
- Standardise tool call response

### ⚙️ Miscellaneous Tasks

- Bump version to 0.5.0
## [0.5.0-rc.3] - 2026-04-17

### 🚀 Features

- Add docker image publishing workflow
- Implement additional tool for tasks and scheduling
- Add http client tool
- Add openapi documentation

### 🐛 Bug Fixes

- Duplicate running schedule

### 📚 Documentation

- Update documentations

### ⚙️ Miscellaneous Tasks

- Remove unused data from fs storage
- Drop windows support (for now) :(
- Bump version to 0.5.0-rc.3
## [0.5.0-rc.2] - 2026-04-16

### 🚀 Features

- Included document is injected directly to context
- Implement additional memory tools
- Detailing in think indicator

### 🐛 Bug Fixes

- Onboarding for discord

### ⚙️ Miscellaneous Tasks

- Install script to directo stable only
- Add update install script
- Bump version to 0.5.0-rc.2
## [0.5.0-rc.1] - 2026-04-15

### 🚀 Features

- Optimize prompt
- Better think indicator
- Adjust tool indicator
- Make python programmatic sandbox tool, need no runtime depedencies (#5)
- Add think tool
- Add agent shared_document
- Adjust runtime path
- Implement simple dreaming
- Adjust dreaming

### 🐛 Bug Fixes

- Multiline textarea not reset
- Usage layout

### 🚜 Refactor

- Optimize chat input

### 📚 Documentation

- Update book

### ⚙️ Miscellaneous Tasks

- Adjust install script
- Bump version to 0.5.0-rc.1
## [0.4.0] - 2026-04-12

### 🚀 Features

- Add usage stats detail in message bubble
- Add usage analytics page
- Adjust token user by channel type
- Adjust chat layout
- Implement subagent tool

### 🐛 Bug Fixes

- Agent generation cli command
- Dropdown on analytics

### 🚜 Refactor

- Adjust history schema and fix dedup on webui
- Adjust analytics layout
- Adjust prompt function

### ⚙️ Miscellaneous Tasks

- Bump version to 0.4.0
## [0.3.3] - 2026-04-11

### 🐛 Bug Fixes

- Title too long
- Reindex error on windows
- Docker dist

### 💼 Other

- Remove subagent capabilities

### ⚙️ Miscellaneous Tasks

- Fix docker image build
- Bump version to 0.3.2
- Temporarily remove docker publish
- Bump version to 0.3.2
- Bump version to 0.3.3
## [0.3.1] - 2026-04-10

### 🐛 Bug Fixes

- Remove unused docker files
- Various release hotfixes

### ⚙️ Miscellaneous Tasks

- Add docker release
- Update lock
- Bump version to 0.3.1
## [0.3.0] - 2026-04-10

### 🚀 Features

- Add copy button to chat balloon
- Adjust thinking and tool calls debug hook

### ⚙️ Miscellaneous Tasks

- Remove unused route
- Bump version to 0.3.0
## [0.3.0-rc.7] - 2026-04-10

### 🐛 Bug Fixes

- Surreal storage
- Ensure Windows compatibility by using PathBuf for all filesystem paths
- Include .exe files in GitHub release artifacts

### ⚙️ Miscellaneous Tasks

- Add rust caching
- Add rust caching
- Update lock
- Bump version to 0.3.0-rc.7
## [0.3.0-rc.6] - 2026-04-09

### ⚙️ Miscellaneous Tasks

- Windows installer script
- Bump version to 0.3.0-rc.6
## [0.3.0-rc.5] - 2026-04-09

### ⚙️ Miscellaneous Tasks

- Window installer build
- Bump version to 0.3.0-rc.5
## [0.3.0-rc.4] - 2026-04-09

### ⚙️ Miscellaneous Tasks

- Fix windows-installer build error
- Bump version to 0.3.0-rc.4
## [0.3.0-rc.3] - 2026-04-09

### 🚀 Features

- Implement various dm tools
- Tool adjustment

### ⚙️ Miscellaneous Tasks

- Bump version to 0.3.0-rc.3
## [0.3.0-rc.2] - 2026-04-09

### 🚀 Features

- Adjust how thinking progress is implemented
- Adjust webui to the new thinking flow
- Adjust default and system prompt
- Adjust onboarding and add command to generate new agent
- Tweak styling
- Add windows  support
- Adjust light theme coloscheme
- Adjust codeblock
- Syntax hightlighting
- Adjust chat text input
- Adjust layout
- Tweak paddings and layouts
- Add utility to modify primary documetns of agents
- Replace chat header with topic title
- Add delete session
- Add logo
- Implement date picker for task
- Add telegram channel

### 🐛 Bug Fixes

- Windows build

### ⚙️ Miscellaneous Tasks

- Delete default vizier agent
- Rename template file
- Bump version to 0.3.0-rc.2
- Fix windows build
- Bump version to 0.3.0-rc.2
- Remove arm 64 windows release
- Bump version to 0.3.0-rc.2
## [0.3.0-rc.1] - 2026-04-04

### 🚀 Features

- Implement inter-agent communication
- Add basic structure to skill system
- Change scheduler interval to 1m
- Implement topic creation
- Add local mcp server integration
- Implement http mcp server
- Implement topic switching on discord
- Optimize default AGENT.md
- Implement heartbeat loop
- Make env on mcp not mandatory
- Add dockerfile mode to docker shell mode
- Implement memory and task CRUD API
- Implement new channel api
- Implement auth layer to http channel
- Implement new webui
- Tweak some design
- Implement subagent tools
- Adjust subagent description
- Unrendered table

### 🐛 Bug Fixes

- Missing skill table
- Missing openrouter implementation

### 🚜 Refactor

- Restructure agent code
- Restructure request struct
- Change fs file directory
- Improve agent process handling

### 📚 Documentation

- Update install instruction
- Fix subagent configuration details and update intro (#3)

### ⚙️ Miscellaneous Tasks

- Add remote install script
- Update repository ownership
- Remove unused file
- Remove old api
- Bump version to 0.3.0-rc.1
## [0.2.3] - 2026-03-26

### 🐛 Bug Fixes

- Separate session for each task running

### 📚 Documentation

- Fix docs numbering and paging

### ⚙️ Miscellaneous Tasks

- Bump version to 0.2.3
## [0.2.2] - 2026-03-25

### 🐛 Bug Fixes

- Remove summary in favor of session window
- When init session using fs storage

### ⚙️ Miscellaneous Tasks

- Bump version to 0.2.2
## [0.2.1] - 2026-03-24

### 💼 Other

- Missing document_index table

### 📚 Documentation

- Fix ascii diagram

### ⚙️ Miscellaneous Tasks

- Remove useless ci
- Bump version to 0.2.1
## [0.2.0] - 2026-03-24

### 🚀 Features

- Implement modular storage and filesystem based storage
- Change id of history based on provider
- Implement multiple embedding providers
- Add env interpolation support
- Add anthropic, openai, and gemini provider
- Add timeout logics
- Implement chat intteruption
- Implement cursor pagination
- Implement sliding window for session history
- Implement image based docker sandboxing
- Reimplement turn depth as thinking depth
- Recall old history on session start
- Implement embedded document

### 🐛 Bug Fixes

- Missing context on interruption
- Timeout now canceling tool call

### 💼 Other

- Update loading agent config behaviour
- Rename IDENT.md to IDENTITY.md
- Add package keyword

### 🚜 Refactor

- Make sessions processes shared its agent
- Make db/storage modular

### 📚 Documentation

- Update documentation

### ⚙️ Miscellaneous Tasks

- Bump version to 0.2.0
## [0.2.0-rc.5] - 2026-03-20

### 🚀 Features

- Make Python an optional feature
- [**breaking**] Make Python an opt-in feature (not default)
- Transparent thinking feature
- Add simpler tui

### 🚜 Refactor

- Refine config and init process
- Refine config and init behaviour

### 📚 Documentation

- Book scaffold
- Add chapter 1 of documentation
- Add book pages workflow

### ⚙️ Miscellaneous Tasks

- Bump version to 0.2.0-rc.5
## [0.2.0-rc.4] - 2026-03-17

### 🐛 Bug Fixes

- Python bundling

### ⚙️ Miscellaneous Tasks

- Bump version to 0.2.0-rc.4
## [0.2.0-rc.3] - 2026-03-17

### 🐛 Bug Fixes

- Bin dir
- Macos build run error

### ⚙️ Miscellaneous Tasks

- Bump version to 0.2.0-rc.3
## [0.2.0-rc.2] - 2026-03-17

### 🐛 Bug Fixes

- Webui missing asset error on SPA route
- Formatting
- Binstall release

### 🚜 Refactor

- Spawn agent by session
- Simplify transport with broadcast

### 📚 Documentation

- Update readme

### ⚙️ Miscellaneous Tasks

- Bump version to 0.2.0-rc.2
## [0.2.0-rc.1] - 2026-03-16

### 🚀 Features

- Setup webui subproject
- Embed webui to vizier
- Implement stale session collector
- Implement rudementary chat interaction in webui
- Migrate db to surrealdb
- Allow user to add workspace from params when onboarding
- Use fastembed embedding model
- Add primary documents as system prompts
- Implement custom vector memory
- Implement multi agent orchestration
- Refine system prompts
- Add scheduler and task system
- Implement initiative on silent read
- Auto download model on ollama provider
- Fix locking issue
- Loading bar on downloading ollama model
- Implement python sandboxing
- Implement programmatic tool calling
- Configurable ptc
- Implement .env settings
- Add python_tools_docs for programmatic_tools discovery
- Implement new web ui base layout
- Reimplement webui chat
- Implement persistance history
- Map chat response
- Change package name

### 🐛 Bug Fixes

- Duplicate tool name
- Publishing error
- Adjust include list
- Include list

### 💼 Other

- Repeat answer
- Version
- Version

### 🚜 Refactor

- Code cleanup
- Development justfile
- Remove debug log
- Optimize multi-agent memory
- Change session to process-based
- Adjust discord_send_message description
- Optimize default AGENT.md
- Unify schemas into one module
- Simplify ptc
- Refactor system prompts
- Move embedder as deps

### 📚 Documentation

- Update readme

### ⚙️ Miscellaneous Tasks

- Modify run command in Readme.md
- Update GitHub Sponsors username in FUNDING.yml
- Remove unused markdown
- Removed unused md file
- Change package name
- Adjust package to publishing
- Add workflows
- Fix workflow
- Bump version to 0.2.0-rc.1
- Fix build error
- Fix build error
- Bump version to 0.2.0-rc.1
## [0.1.4] - 2026-02-22

### ⚙️ Miscellaneous Tasks

- Release v0.1.4
## [0.1.3] - 2026-02-22

### 🚀 Features

- Adjust memory summarising

### 🐛 Bug Fixes

- Compilation error
- Typo from 'etch' to 'etc' in Readme.md
- Can't connect to sqlite
- Default config path

### 💼 Other

- Version

### 📚 Documentation

- Add update instruction

### ⚙️ Miscellaneous Tasks

- Add release workflow
- Fix undetected github workflow
- Add workflow cache
- Fail to push release
- Release v0.1.3
## [0.1.1] - 2026-02-21

### 🚀 Features

- Add help message

### 💼 Other

- Add additional metadata
- Version

### 📚 Documentation

- Update readme
## [0.1.0] - 2026-02-21

### 🚀 Features

- Add basic discord functionality
- Add short term memory
- Refine discord ux (continious thinking, multipart long message)
- Implement brave search tools
- Implement basic document based memory
- Add rest api channel (mainly for debugging)
- Improve memory and add memory utilities
- Hardcode default worker threads
- Implement vector memory
- Adjust default templates
- Implement websocket channels
- Add cli exec tool
- Add onboarding command
- Adjust default log behaviour
- Add foundation for tui
- Rewrite vector memory with sqlite

### 💼 Other

- Readjust config structure
- Initial release
- Adjust crates name

### 🚜 Refactor

- Add middleware to transport

### 📚 Documentation

- Update readme
