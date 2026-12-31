// The tools an agent works on a project with, offered on that project's conversations while one is
// open: the desktop app says what to declare, decides what may run, and runs it.

import { transport, type ProjectTools } from '../../api/transport'
import { projectHost } from '../../stores/projects'
import { topicKey } from '../../stores/connection'
import { offerChanged } from '../../stores/remote'
import { whenClosed } from '../../stores/turns'
import { registerClientCategory, registerTopicClientTools, type ClientCallContext, type ClientToolDefinition, type ClientToolRegistration } from '../clientTools'
import type { Scope } from '../projects'
import { setTopicNotes } from '../topicNotes'

async function handle(projectId: string, tool: string, args: Record<string, unknown>, ctx: ClientCallContext) {
    const projects = transport.desktop?.projects
    if (!projects) throw new Error('unsupported: projects are only in the desktop app')
    const cancel = () => void projects.cancel(ctx.callId).catch(() => {})
    ctx.signal?.addEventListener('abort', cancel, { once: true })
    return projects
        .call({ projectId, topicId: ctx.topicId, callId: ctx.callId, tool, args })
        .finally(() => ctx.signal?.removeEventListener('abort', cancel))
}

export function projectToolRegistrations(projectId: string, declared: ProjectTools): ClientToolRegistration[] {
    return declared.tools.map((definition) => ({
        definition: definition as ClientToolDefinition,
        handle: (args, ctx) => handle(projectId, definition.name, args, ctx),
        placement: 'trail' as const,
        device: { label: 'Project files and commands', remote: true },
    }))
}

/**
 * Offers a conversation its project's tools, kept to what the project is now. `offered` settles once
 * a message can carry them.
 */
export function offerProjectTools({ agentId, projectId, topicId }: Scope): { offered: Promise<void>; stop: () => void } {
    const projects = transport.desktop?.projects
    if (!projects) return { offered: Promise.resolve(), stop: () => {} }
    const key = topicKey(agentId, topicId)
    let stopped = false
    let asked = 0
    let undo: (() => void)[] = []
    let dropTools = () => {}
    const offer = async () => {
        const mine = ++asked
        const declared = await projects.tools(projectId, topicId)
        if (stopped || mine !== asked) return
        undo.forEach((f) => f())
        dropTools()
        dropTools = registerTopicClientTools(key, projectToolRegistrations(projectId, declared))
        undo = [registerClientCategory(declared.category), setTopicNotes(key, declared.notes)]
        offerChanged(key)
    }
    const again = () => offer().catch((e: unknown) => console.warn('project: its tools could not be offered', e))
    const offered = again()
    let unlisten = () => {}
    void projectHost().then((host) => {
        if (stopped) return
        // The branch, the settings, the instructions and the skills are all files of the folder.
        unlisten = host.subscribe((event) => event.type === 'changed' && event.projectId === projectId && void again())
    })
    return {
        offered,
        stop: () => {
            stopped = true
            unlisten()
            undo.forEach((f) => f())
            // A turn still running keeps calling the project's tools after the page is left.
            whenClosed(agentId, topicId, dropTools)
        },
    }
}
