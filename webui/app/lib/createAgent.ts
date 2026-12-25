import { ApiError } from '../api/client'
import { createAgent } from '../api/endpoints/agents'
import type { UploadInit } from '../api/transport/common'
import { importAgent, type ImportChoices } from '../api/endpoints/agentFile'
import { createIntegration, setGrant } from '../api/endpoints/integrations'
import { useAgents } from '../stores/agents'
import { grantedFamilies, type AgentDraft } from './agentDraft'
import { toInput } from './agentForm'

/** A piece set up after the agent existed that didn't take: the agent stays, and this says what is missing. */
export type CreateFailure = { step: string; message: string }

export type Created = { agentId: string; failures: CreateFailure[] }

const messageOf = (e: unknown, fallback: string) => (e instanceof ApiError || e instanceof Error ? e.message : fallback)

/**
 * Create the agent a draft describes: the agent, then what it may change on its own, then each
 * addon. Grants and addons live apart from the config, so they can only follow it; one that fails
 * is reported and never undoes the agent. A refused agent throws with the server's reason.
 */
export async function createFromDraft(draft: AgentDraft): Promise<Created> {
    const { agentId, name } = draft.form
    const agents = useAgents.getState()
    agents.startCreating({ agentId, name })
    try {
        try {
            await createAgent(toInput(draft.form))
        } catch (e) {
            throw new Error(messageOf(e, 'The agent could not be created.'))
        }
        const failures: CreateFailure[] = []
        for (const family of grantedFamilies(draft.selfManage)) {
            try {
                await setGrant(agentId, family, true)
            } catch (e) {
                failures.push({ step: `self-management (${family})`, message: messageOf(e, 'It was refused.') })
            }
        }
        for (const addon of draft.addons) {
            try {
                await createIntegration(agentId, { kind: addon.kind, name: addon.name, settings: addon.settings })
            } catch (e) {
                failures.push({ step: addon.name, message: messageOf(e, 'It was refused.') })
            }
        }
        await useAgents.getState().refresh()
        return { agentId, failures }
    } finally {
        useAgents.getState().finishCreating(agentId)
    }
}

/**
 * Create the agent from an imported file: one call that brings everything or nothing, with the
 * same pending tile as a create. A refusal throws with the server's reason.
 */
export async function importFromFile(file: File, choices: ImportChoices, onProgress?: UploadInit['onProgress']): Promise<Created> {
    const { agent_id: agentId, name } = choices.agent
    useAgents.getState().startCreating({ agentId, name })
    try {
        try {
            await importAgent(file, choices, { onProgress })
        } catch (e) {
            // The field says which row of the page to point at.
            const field = e instanceof ApiError ? (e.data as { field?: string } | undefined)?.field : undefined
            throw Object.assign(new Error(messageOf(e, 'The agent could not be imported.')), { field })
        }
        await useAgents.getState().refresh()
        return { agentId, failures: [] }
    } finally {
        useAgents.getState().finishCreating(agentId)
    }
}
