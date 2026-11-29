import {
    appFiles,
    appFrameTicket,
    appQuery,
    callAppFunction,
    moveAppFile,
    sendAppChat,
    uploadAppFile,
} from '../../../api/endpoints/apps'
import { pageTools } from '../../../lib/apps/pageTools'
import { fileToBase64 } from '../../../lib/upload'
import type { AppHost } from './SandboxedPage'

/** Run a function for the page; anything short of an output rejects with why. */
async function call(appId: string, name: string, input: unknown): Promise<unknown> {
    const result = await callAppFunction(appId, name, input)
    if (result.status === 'ok') return result.output ?? null
    throw Object.assign(new Error(result.reason), { code: result.status })
}

/** What the host does for an app's frame: its tickets, database and functions (spec 072). */
export const appHost = (appId: string): AppHost => ({
    appId,
    ticket: (version) => appFrameTicket(appId, version),
    query: (sql, params, mode) => appQuery(appId, sql, params, mode),
    call: (name, input) => call(appId, name, input),
    send: async (topic, text, files, gestureAt) => {
        await sendAppChat(appId, topic, text, files, gestureAt)
    },
    upload: async (topic, name, bytes) => uploadAppFile(appId, topic, name, await fileToBase64(new Blob([bytes]))),
    files: async (topic, op, file) => (op === 'list' ? appFiles(appId, topic) : moveAppFile(appId, topic, file, op)),
    tools: pageTools(appId),
})
