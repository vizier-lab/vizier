import { API_BASE } from '../../../api/client'
import { addAppFile, appFileContent, appFiles, appFrameTicket, appQuery, appTestQuery, type AppDetail, type AppFileEntry } from '../../../api/endpoints/apps'
import { sideChannel, topicFiles } from '../../../api/endpoints/chat'
import { transport } from '../../../api/transport'
import { emitAppData } from '../../../lib/apps/events'
import { pageTools } from '../../../lib/apps/pageTools'
import type { TestRun } from '../../../lib/apps/testRun'
import { fileToBase64, uploadFile } from '../../../lib/upload'
import { sidebarKey, useAppSidebar } from '../../../stores/appSidebar'
import { useTurns } from '../../../stores/turns'
import type { AppHost } from './SandboxedPage'

/** A page may send only this often. */
const SENDS_PER_MINUTE = 20

type Sendable = { filename: string; content: { local: string } }

const conversationFiles = async (appId: string, agentId: string, topicId: string) =>
    (await topicFiles(agentId, topicId, 0, 200, sideChannel(appId))).items ?? []

const entryOf = (file: { file_id: string; filename: string; mime_type: string; size: number }): AppFileEntry => ({
    id: file.file_id,
    name: file.filename,
    media_type: file.mime_type,
    size: file.size,
    scope: 'conversation',
})

const asFile = (name: string, mediaType: string, base64: string) =>
    new File([Uint8Array.from(atob(base64), (c) => c.charCodeAt(0))], name, { type: mediaType })

/** What the host does for an app's frame: its tickets, database, files and messages. */
export function appHost(app: Pick<AppDetail, 'id' | 'name' | 'current_version'>, agentId: string): AppHost {
    const sent: number[] = []
    // Files handed to the conversation join it with the message that carries them.
    const waiting = new Map<string, Sendable>()

    const share = async (file: File): Promise<AppFileEntry> => {
        const uploaded = await uploadFile(file)
        const content = uploaded.content as { local: string }
        const id = content.local.split('/').pop() ?? content.local
        waiting.set(id, { filename: file.name, content })
        return { id, name: file.name, media_type: file.type, size: file.size, scope: 'conversation' }
    }

    const attachment = async (topic: string, id: string): Promise<Sendable> => {
        const held = waiting.get(id)
        if (held) return held
        const upload = (await conversationFiles(app.id, agentId, topic)).find((f) => f.file_id === id)
        if (upload) return { filename: upload.filename, content: { local: `${API_BASE}/files/${upload.file_id}` } }
        const own = await appFileContent(app.id, id)
        await share(asFile(own.name, own.media_type, own.content))
        return [...waiting.values()].pop()!
    }

    return {
        appId: app.id,
        ticket: (version) => appFrameTicket(app.id, version),
        query: (sql, params, mode) => appQuery(app.id, sql, params, mode),
        send: async (topic, text, files) => {
            const now = Date.now()
            while (sent.length && now - sent[0] > 60_000) sent.shift()
            if (sent.length >= SENDS_PER_MINUTE) throw Object.assign(new Error('rate_limited'), { code: 'rate_limited' })
            sent.push(now)
            const attachments: Sendable[] = []
            for (const id of files) attachments.push(await attachment(topic, id))
            const data = { app: { id: app.id, name: app.name, version: app.current_version } }
            useTurns.getState().clientEvent(agentId, topic, text, data, undefined, undefined, attachments)
        },
        upload: async (_topic, name, bytes) => share(new File([bytes], name)),
        files: async (topic, op, file) => {
            if (op === 'list') {
                const own = (await appFiles(app.id)) ?? []
                return [...own, ...(await conversationFiles(app.id, agentId, topic)).map(entryOf)]
            }
            if (op === 'keep') {
                const upload = (await conversationFiles(app.id, agentId, topic)).find((f) => f.file_id === file)
                if (!upload) throw new Error('file not found')
                const bytes = await (await transport.fetchFile(`/files/${upload.file_id}`)).blob()
                return addAppFile(app.id, upload.filename, await fileToBase64(bytes), 'conversation')
            }
            const own = await appFileContent(app.id, file)
            return share(asFile(own.name, own.media_type, own.content))
        },
        tools: pageTools(app.id),
        sidebar: sidebarHost(sidebarKey(app.id)),
    }
}

const sidebarHost = (key: string): AppHost['sidebar'] => ({
    set: (value) => useAppSidebar.getState().set(key, value),
    attach: (send) => useAppSidebar.getState().attach(key, send),
})

/** The host of a test run's frame: the copy of the data, and nothing sent, kept or saved. */
export function testHost(app: Pick<AppDetail, 'id' | 'name' | 'current_version'>, agentId: string, run: TestRun): AppHost {
    const real = appHost(app, agentId)
    return {
        ...real,
        ticket: async () => ({ path: run.test.path }),
        query: async (sql, params, mode) => {
            const result = await appTestQuery(app.id, sql, params, mode)
            // The page hears of its own writes, as it does outside a test.
            if (mode === 'write') emitAppData(app.id, [])
            return result
        },
        send: async (_topic, text) => run.sent(text),
        upload: async () => null,
        files: async (topic, op, file) => (op === 'list' ? real.files(topic, op, file) : null),
        sidebar: sidebarHost(sidebarKey(app.id, true)),
        test: run,
    }
}
