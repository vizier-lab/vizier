// The tools an app's page answers (spec 071 Story 9): the driver calls one, the open page's
// handler runs it. The frame says which names it handles; anything else is answered at once.

import type { ClientToolDefinition } from '../clientTools'

export type PageToolCall = { id: number; name: string; input: unknown }

export type PageToolResult = { ok: true; value: unknown } | { ok: false; error: string }

const UNAVAILABLE = { status: 'unavailable', reason: 'the app page does not handle this right now' }

export class PageTools {
    private send: ((call: PageToolCall) => void) | null = null
    private handled = new Set<string>()
    private pending = new Map<number, { resolve: (v: unknown) => void; reject: (e: Error) => void }>()
    private next = 1

    /** A frame is running the page: calls go to it until it is detached. */
    attach(send: (call: PageToolCall) => void): () => void {
        this.drop()
        this.send = send
        return () => {
            if (this.send === send) this.drop()
        }
    }

    private drop() {
        this.send = null
        this.handled.clear()
        for (const waiting of this.pending.values()) waiting.resolve(UNAVAILABLE)
        this.pending.clear()
    }

    /** The names the page has handlers for now. */
    ready(names: string[]) {
        this.handled = new Set(names)
    }

    result(id: number, answer: PageToolResult) {
        const waiting = this.pending.get(id)
        if (!waiting) return
        this.pending.delete(id)
        if (answer.ok) waiting.resolve(answer.value ?? null)
        else waiting.reject(new Error(answer.error))
    }

    call(name: string, input: unknown): Promise<unknown> {
        const send = this.send
        if (!send || !this.handled.has(name)) return Promise.resolve(UNAVAILABLE)
        const id = this.next++
        return new Promise((resolve, reject) => {
            this.pending.set(id, { resolve, reject })
            send({ id, name, input })
        })
    }
}

const bridges = new Map<string, PageTools>()

/** The bridge to an app's open page. */
export function pageTools(appId: string): PageTools {
    let held = bridges.get(appId)
    if (!held) bridges.set(appId, (held = new PageTools()))
    return held
}

/** The category an app's page tools are declared under; the server accepts no other. */
export const PAGE_TOOL_CATEGORY = 'app'

type ManifestTool = {
    name: string
    description: string
    input_schema?: object
    output_schema?: object
    timeout_secs?: number
    ends_turn?: boolean
}

/** The declarations of a manifest's tools, as a request carries them. */
export function toolDefinitions(manifest: unknown): ClientToolDefinition[] {
    const tools = (manifest as { tools?: unknown } | null | undefined)?.tools
    if (!Array.isArray(tools)) return []
    return (tools as ManifestTool[]).map(
        (tool) =>
            ({
                name: tool.name,
                category: PAGE_TOOL_CATEGORY,
                description: tool.description,
                input_schema: tool.input_schema ?? { type: 'object', properties: {} },
                ...(tool.output_schema ? { output_schema: tool.output_schema } : {}),
                ...(tool.timeout_secs ? { timeout_secs: tool.timeout_secs } : {}),
                ...(tool.ends_turn ? { ends_turn: true } : {}),
            }) as ClientToolDefinition
    )
}
