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
    assert.deepEqual(hiddenEssentialPages(a), ['memory', 'skills', 'dreams', 'artifacts', 'tasks', 'triggers', 'functions'])
    assert.deepEqual(hiddenMenuPages(a), ['channels', 'addons', 'mcp', 'secrets', 'config'])
})

test('a Collaborator sees memory, artifacts and tasks but no settings', () => {
    const a = agent('collaborator', ['chat', 'read_memory', 'read_artifacts', 'read_tasks'])
    assert.deepEqual(hiddenEssentialPages(a), ['functions'])
    assert.deepEqual(hiddenMenuPages(a), ['channels', 'addons', 'mcp', 'secrets', 'config'])
})
