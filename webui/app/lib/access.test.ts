// Unit tests for the page-level access helpers. Run with:
//
//   cd webui && npx vitest run app/lib/access.test.ts
//
// Hiding a nav item is UX only: the server decides (`crates/vizier-core/src/access.rs`) and sends
// its answer as `agent.access`; these helpers only read it.

import { test } from 'vitest'
import assert from 'node:assert/strict'

import {
    allows,
    canEditAgent,
    canManageSecrets,
    canPublishWebhooks,
    hiddenEssentialPages,
    hiddenMenuPages,
    mayAddAddon,
    mayOfferAddon,
    maySelfManage,
    offeredAddons,
    type AgentAction,
    type AccessLevel,
} from './access.ts'

const agent = (level: AccessLevel, actions: AgentAction[]) => ({ agent_id: 'a', access: { level, actions } })

test('an agent without access allows nothing', () => {
    assert.equal(allows({}, 'chat'), false)
    assert.equal(allows(undefined, 'chat'), false)
    assert.equal(canManageSecrets({ access: null }), false)
})

test('helpers read the server’s actions', () => {
    const a = agent('owner', ['chat', 'secrets', 'edit_config'])
    assert.equal(canManageSecrets(a), true)
    assert.equal(canEditAgent(a), true)
    assert.equal(allows(a, 'shell'), false)
})

test('a webhook needs managing tasks and the public webhook action', () => {
    assert.equal(canPublishWebhooks(agent('full', ['manage_tasks'])), false)
    assert.equal(canPublishWebhooks(agent('owner', ['manage_tasks', 'open_public_webhook'])), true)
})

test('a Chat sharee sees only chat', () => {
    const a = agent('chat', ['chat'])
    assert.deepEqual(hiddenEssentialPages(a), ['artifacts', 'tasks', 'triggers', 'connections'])
    assert.deepEqual(hiddenMenuPages(a), ['memory', 'skills', 'functions', 'learning', 'config', 'export', 'secrets'])
})

test('a Collaborator sees memory, artifacts and tasks but no settings', () => {
    const a = agent('collaborator', ['chat', 'read_memory', 'read_artifacts', 'read_tasks'])
    assert.deepEqual(hiddenEssentialPages(a), ['connections'])
    assert.deepEqual(hiddenMenuPages(a), ['functions', 'learning', 'config', 'export', 'secrets'])
})

test('who may read an agent’s platform chats or consultations finds them under Connections', () => {
    assert.deepEqual(hiddenEssentialPages(agent('custom', ['chat', 'read_platform_chats'])), ['artifacts', 'tasks', 'triggers'])
    assert.deepEqual(hiddenEssentialPages(agent('custom', ['chat', 'edit_config'])), ['artifacts', 'tasks', 'triggers'])
})

const shell = { id: 'shell', required_permission: 'agents:shell' }
const metavizier = { id: 'metavizier', required_permission: 'metavizier' }
const search = { id: 'searxng', required_permission: null }

test('an addon is offered only to people who may add it', () => {
    const kinds = [shell, metavizier, search]
    assert.deepEqual(offeredAddons(kinds, [], []), [search])
    assert.deepEqual(offeredAddons(kinds, [], ['metavizier']), [metavizier, search])
    assert.deepEqual(offeredAddons(kinds, ['metavizier', 'searxng'], ['metavizier', 'agents:shell']), [shell])
})

test('an addon needing no permission is open to everyone', () => {
    assert.equal(mayAddAddon(search, []), true)
    assert.equal(mayAddAddon(undefined, []), true)
    assert.equal(mayAddAddon(shell, ['metavizier']), false)
})

test('a new agent is offered addons and self-management only with agents:integrations', () => {
    const shell = { id: 'shell', required_permission: 'agents:shell' }
    const brave = { id: 'brave_search' }
    assert.equal(mayOfferAddon(brave, ['agents:create']), false)
    assert.equal(mayOfferAddon(brave, ['agents:create', 'agents:integrations']), true)
    assert.equal(mayOfferAddon(shell, ['agents:integrations']), false)
    assert.equal(mayOfferAddon(shell, ['agents:integrations', 'agents:shell']), true)
    assert.equal(mayOfferAddon({ ...shell, turned_off: true }, ['agents:integrations', 'agents:shell']), false)
    assert.deepEqual(offeredAddons([{ ...brave, turned_off: true }], [], ['agents:integrations']), [])
    const browser = { id: 'web_browser' }
    assert.equal(mayOfferAddon(browser, ['agents:integrations']), false, 'a feature of the app now')
    assert.deepEqual(offeredAddons([browser, { id: 'computer_use' }, brave], [], []), [brave])
    assert.equal(maySelfManage(['agents:create']), false)
    assert.equal(maySelfManage(['agents:integrations']), true)
})
