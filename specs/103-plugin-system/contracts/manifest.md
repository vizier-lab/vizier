# Contract: `vizier-plugin.yaml`

At the root of the package. Unknown keys are refused, naming the key, so a typing mistake is found. `manifest: 1` is this version.

```yaml
manifest: 1
id: data_guard                  # [a-z][a-z0-9_]{1,31}
name: Data Guard
version: 1.4.0                  # semver
summary: Stops customer data from leaving in messages, tool calls and replies.
description: README.md          # a file, or text
icon: icon.svg
author: Harbour IT
license: MIT
homepage: https://harbour.example/data-guard
vizier: ">=0.21"
systems: [linux-x64, macos-arm64]     # left out: all

run:                            # exactly one of the three
  command: [node, dist/main.js] #   a local program, speaking MCP over stdio
  # url: https://…/mcp          #   a remote service, MCP over HTTP
  # scripts: true               #   embedded scripts only
  isolation: shared             # shared | agent
  settings: request             # request | env: for a server that reads them only at start
  start_timeout: 30s

build:
  commands: [[sh, ./install.sh]]
  systems: { windows-x64: [[cmd, /c, install.cmd]] }
  timeout: 10m

requires:
  programs:
    - name: Node.js
      check: [node, --version]
      version: ">=20"
      for: [build, run]
      why: To build and run
      optional: false
      help: https://nodejs.org
      install: { linux: sudo apt install nodejs, macos: brew install node }
  plugins:
    - id: ticket_desk
      version: "^2"
      source: { git: https://github.com/harbour/ticket-desk }
      why: To find open tickets
      optional: false

permissions:
  tools: [memory_search, memory_write]    # tools its hooks may call
  model: Search results are sent to it    # why; left out: it can't ask one
  notes: true                             # may tell the agent something
  files: true                             # may read attached files
  network: [harbour.example]              # what it says it uses; shown, not enforced

settings:
  - key: words
    label: Words that mark a customer
    type: string_list           # the types of a built-in addon, and `model`
    for: agent                  # agent | install
    required: true
    sent_to: false              # true: this decides where a secret goes

tools: { }                      # present: its MCP tools become the addon's tools
  # only: [ticket_search]       #   some of them
  # hidden: [customer_find]     #   for other plugins, not for agents

hooks:
  - id: outgoing
    at: before_tool             # message | before_tool | after_tool | reply | handover
    tools: all                  # or a list; tool points only
    guard: true
    timeout: 5s                 # at most 60s
    on_failure: deny            # go_on | deny
    after: false                # true: runs afterwards and can't change or deny
    script: hooks/outgoing.py   # embedded; left out: sent to the program
    tells_agent: Output is shortened. Put `rtk proxy` before a command for all of it.

channel:
  name: Matrix
  icon: matrix.svg
  settings: [ … ]
  limits: { message: 4000 }

webui:
  look: look.json
  pages:    [{ id: log, title: Guard log, icon: shield, at: rail, file: webui/log.html }]
  widgets:  [{ id: blocked, title: Blocked today, file: webui/w.html, corner: bottom-right, offset: [36, 148], size: [240, 120], screens: [chat], phone: collapsed }]
  overlays: [{ id: mark, file: webui/mark.html, screens: [chat] }]
  results:  [{ tool: ticket_search, file: webui/tickets.html }]
  actions:  [{ id: ticket, title: Make a ticket, icon: ticket, at: message }]
  abilities: [read_context, call_plugin]
```

- `at` for a page: `rail`, `agent`, `settings`, `home`, `panel`. For an action: `message`, `composer`, `search`.
- `abilities`: `read_context`, `read_conversation`, `call_plugin`, `open_screen`, `notice`, `suggest_message`.
- Icons are names from the design catalogue, or files in the package for `icon` and `channel.icon`.
- Every file named must be in the package. A link that leaves it is refused.
- `on_failure` of a guard is `deny` while its plugin is required, whatever the manifest says.
- A prebuilt archive has no `build`. `systems` then says where it runs.

## The smallest plugin

An MCP server that exists already:

```yaml
manifest: 1
id: weather
name: Weather
version: 1.0.0
summary: Forecasts for a place.
vizier: ">=0.21"
run: { command: [uvx, weather-mcp] }
tools: {}
```
