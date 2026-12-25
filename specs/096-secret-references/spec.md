# Feature Specification: Secret References and Global Secrets

**Feature Branch**: `096-secret-references`

**Created**: 2026-12-25

**Status**: Draft

**Input**: User description: people and agents can store secrets, but connection settings can't use them. Let a connection's secret fields refer to a stored secret, and add global secrets, with their own permission, that only global MCP servers can use.

**Mockup**: [mockup.html](mockup.html)

## User Scenarios & Testing *(mandatory)*

### User Story 1 - Use an agent's secret in its connection (Priority: P1)

A person sets up a connection for an agent (a bot, an addon or an MCP server). In a secret field they press the key button and choose one of that agent's secrets instead of pasting the value. The field shows which secret it uses.

**Why this priority**: This is the gap. Today a stored value can't be viewed or reused, so the same credential has to be found and pasted again.

**Independent Test**: Store a token as an agent secret, choose it in an MCP server's header, and check the server receives the real token while the saved settings hold only the reference.

**Acceptance Scenarios**:

1. **Given** an agent with a secret, **When** a person chooses it in a connection's secret field and saves, **Then** the connection works with the secret's value.
2. **Given** a field with text around the secret (`Bearer ${secret:LINEAR_TOKEN}`), **When** the connection is used, **Then** only the reference is replaced and the rest is kept.
3. **Given** a saved reference, **When** the connection is opened again, **Then** the reference is readable, the secret's name is stated, and the value appears nowhere.
4. **Given** a field with a typed value, **When** it is shown, **Then** it is masked as today.
5. **Given** an agent allowed to manage its own connections, **When** it saves one with a reference to its own secret, **Then** it is accepted and works the same way.

---

### User Story 2 - Change a credential in one place (Priority: P1)

A token expires. The person replaces the secret's value once, and everything that refers to it uses the new value.

**Why this priority**: Without this a reference is no better than a copy.

**Independent Test**: Use one secret in two connections, replace its value, and check both use the new one without being edited or restarted by hand.

**Acceptance Scenarios**:

1. **Given** a bot whose token is a reference, **When** the secret is replaced, **Then** the bot reconnects with the new token by itself.
2. **Given** a reply is running, **When** a secret it relies on is replaced, **Then** the reply is not stopped and the next one uses the new value.
3. **Given** a reference to a secret that doesn't exist, **When** the connection is shown, **Then** it is not working, names the missing secret and says how to fix it.
4. **Given** that missing secret is then added, **Then** the connection starts working without being edited.

---

### User Story 3 - Share a credential through global secrets (Priority: P2)

Someone who administers the install stores a global secret and uses it in a global MCP server. Agents connected to the server use its tools without anyone seeing the credential.

**Why this priority**: Global servers have no agent whose secrets they could use, so they need a store of their own. It builds on Story 1.

**Independent Test**: Add a global secret, use it in a global server, connect two agents, and check both can use the tools and neither can read the secret.

**Acceptance Scenarios**:

1. **Given** a person with the global secrets permission, **When** they open Settings, **Then** they find a Global secrets page to add, replace and delete secrets, showing where each is used.
2. **Given** a global secret used by a global server, **When** a connected agent uses the server, **Then** it works, and the agent can't list, read or name the secret.
3. **Given** an agent's own connection, **When** someone enters a reference to a global secret, **Then** saving is refused with the reason.
4. **Given** a global server, **When** someone enters a reference to an agent's secret, **Then** saving is refused with the reason.

---

### User Story 4 - Keep secrets from being sent elsewhere (Priority: P2)

Someone may manage connections but not secrets. They can see which secret a connection uses, but can't use the connection to get its value.

**Why this priority**: Pointing a connection at one's own address would otherwise reveal a value that nobody is allowed to view.

**Independent Test**: As a person with connection rights only, try to add a reference and to change the address of a connection that has one; both are refused.

**Acceptance Scenarios**:

1. **Given** a person without the matching secrets permission, **When** they add or change a reference, **Then** it is refused with the reason.
2. **Given** a connection with a reference, **When** that person changes its settings, such as where it connects or what it runs, **Then** it is refused, and the form shows those fields locked with the reason.
3. **Given** the same connection, **When** that person turns it off or deletes it, **Then** it is allowed.
4. **Given** an agent acting for a person, **When** it makes any of these changes, **Then** that person's permissions decide.

---

### User Story 5 - Delete a secret that is in use (Priority: P3)

A person deletes a secret, perhaps because it leaked. They are told what will stop, and can go ahead.

**Why this priority**: It prevents surprises but is not needed for the rest to work.

**Independent Test**: Delete a secret used by two connections; check both are named first, and both stop using it afterwards.

**Acceptance Scenarios**:

1. **Given** a secret in use, **When** a person deletes it, **Then** the confirmation names the connections that will stop working.
2. **Given** they confirm, **Then** the secret is deleted and those connections show it as missing.

### Edge Cases

- Two agents each have a secret with the same name holding different bot tokens: this is not a duplicate token.
- The same bot token is used twice, once typed and once by reference, or through two secrets: it is refused as a duplicate, as today, including when a secret is replaced with a token already in use.
- A field refers to several secrets: each is replaced; if any is missing, the connection doesn't start.
- A secret's value itself looks like a reference: it is used as it is and not looked up again.
- A secret holds characters the field can't carry, such as a line break in a header: the connection shows as not working and says which secret is at fault, without its value.
- Text that only resembles a reference (`${HOME}`) is left alone.
- A reference is typed into a field that isn't secret, such as a URL: saving is refused, with the fields where it can be used.
- An old connection still shared by several agents: references are refused, because there is no single agent to take the secret from.
- A service sends the credential back in an error: it is removed before the error is shown, logged or given to the agent.
- Stored secrets can't be read for a moment: running connections keep going, none starts with a missing value, and it is tried again.
- An agent is exported and imported: references travel, values don't, and the import lists the secrets it needs. Importing under another name breaks nothing.

## Requirements *(mandatory)*

### Functional Requirements

**References**

- **FR-001**: A secret field of a connection MUST accept a reference to a stored secret, alone or within other text: `${secret:NAME}` for the agent's own, `${global:secret:NAME}` for a global one.
- **FR-002**: An agent's connection MUST only refer to that agent's secrets, and a global MCP server only to global secrets. Anything else MUST be refused when saving, with the reason.
- **FR-003**: References MUST be refused in fields that are not secret, and in old connections shared by several agents.
- **FR-004**: The connection MUST store the reference and never a copy of the value. The value is looked up when the connection is used.
- **FR-005**: References MUST be shown readable to anyone who may see the connection's settings. A field without a reference MUST stay masked. In a field with one, the text typed around it is shown too (`Bearer `), and the form MUST say so.
- **FR-006**: Typed values MUST keep working as today, and existing connections MUST NOT need any change.
- **FR-007**: This MUST apply to every kind of connection with a secret field, including kinds added later.

**Changes to a secret**

- **FR-008**: Adding, replacing or deleting a secret MUST take effect in every connection that refers to it, without editing or restarting anything by hand and without stopping a running reply.
- **FR-009**: A connection that refers to a missing secret MUST NOT start or send the reference text anywhere. It MUST show as not working and name the secret.
- **FR-010**: The rule that a bot token is used once MUST compare actual tokens, not references. It MUST be checked when a connection is saved and when a secret used by one is replaced; the change that would break it is refused.

**Global secrets**

- **FR-011**: People with a new, separate permission MUST be able to add, replace, delete and list global secrets. Names and values follow the rules of agent secrets.
- **FR-012**: A global secret's value MUST never be shown after it is saved, and MUST be protected in storage as agent secrets are.
- **FR-013**: Every change to a global secret MUST be recorded with who, when and which name, never the value.
- **FR-014**: Agents MUST NOT be able to list, read or change global secrets, by any tool or when acting for a person.

**Permissions**

- **FR-015**: Adding or changing a reference MUST require both the right to manage the connection and the right to manage the secret it names.
- **FR-016**: While a connection has a reference, changing any of its settings MUST require the same rights, since where it connects or what it runs decides who receives the value. Turning it off, deleting it or removing the reference MUST need only the right to manage the connection.
- **FR-017**: An agent acting for a person MUST be held to that person's permissions. An agent acting for itself MAY refer to its own secrets where it may manage the connection.

**Keeping values private**

- **FR-018**: A looked-up value MUST NOT appear in settings, status, errors, logs, recorded activity, change history or exports.

**Screens**

- **FR-019**: Every secret field MUST offer a button that lists the secrets usable there and inserts the chosen one, keeping other text in the field. It MUST be offered only to people who may use them, with a way to add a secret without losing what is in the form.
- **FR-020**: A field with a reference MUST state in words which secret it uses.
- **FR-021**: The agent's Secrets page and the Global secrets page MUST show which connections use each secret.
- **FR-022**: Deleting a secret in use MUST first name the connections that will stop working, and then be allowed.
- **FR-023**: Screens MUST follow the reviewed mockup, in both themes. On a phone, a header or variable name MUST be readable in full beside or above its value.

**Agents**

- **FR-024**: Agents that manage their own connections MUST be told they can use references, and to prefer them to raw values.

### Key Entities

- **Agent secret**: exists today. A named value of one agent. Gains the list of connections that use it.
- **Global secret**: a named value of the install, unique by name, with a record of its changes. Belongs to no agent.
- **Secret reference**: the text in a secret field that names a secret and whether it is the agent's or global.
- **Connection**: a channel, addon or MCP server of one agent, or a global MCP server. Its secret fields hold typed values, references or both.

## Success Criteria *(mandatory)*

### Measurable Outcomes

- **SC-001**: A person can use a stored secret in a connection in under 30 seconds, without typing the reference.
- **SC-002**: Replacing a credential used by any number of connections takes one edit, and all of them use the new value within 10 seconds or, for a reply already running, from the next one.
- **SC-003**: A search of settings, logs, activity, change history and exports finds no looked-up value.
- **SC-004**: Every attempt to add a reference, or to redirect a connection that has one, without the secrets permission is refused.
- **SC-005**: All connections that exist before the upgrade keep working unchanged.
- **SC-006**: Everyone who opens a connection with a missing secret can tell from that screen which secret to add.

## Assumptions

- Global secrets are used only by global MCP servers. Letting agents' own connections use them is out of scope: any agent's owner could then send one to an address of their own.
- Model provider keys, triggers and the web interface's own sign-in are out of scope.
- The agent's name is not part of a reference, since a connection only ever uses its own agent's secrets.
- Roles that already hold every permission get the new one. Other roles don't, until someone grants it.
- An agent can already read its own secrets from a script, so referring to them gives it nothing new.
- A secret's name is not itself secret.
- Expiry, automatic rotation, version history and outside secret stores are out of scope.
- Builds on agent secrets (027), connections (016, 017), global servers (084) and export and import (087, 093).
- The mockup was reviewed in conversation on 2026-12-25.
