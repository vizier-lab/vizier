// The tools of an app on this computer, offered on its conversations: the desktop app says what
// to declare and runs each call; this hands the call over and uploads the files a result carries.

import { request } from '../../api/client'
import { transport } from '../../api/transport'
import type { AppTools } from '../../api/transport'
import { runTestTool } from './appTest'
import { withFiles, type ClientCallContext, type ClientResultFile, type ClientToolDefinition, type ClientToolRegistration } from '../clientTools'

async function upload(name: string, content: string): Promise<string> {
    const res = await request<{ file_id: string }>('POST', '/files/upload', { file: content, filename: name })
    return res.file_id
}

async function handle(appId: string, tool: string, args: Record<string, unknown>, ctx: ClientCallContext) {
    const desktop = transport.desktop
    if (!desktop) throw new Error('unsupported: apps are only in the desktop app')
    if (tool.startsWith('test_')) {
        const { result, picture } = await runTestTool(appId, tool, args)
        if (!picture) return result
        const file_id = await upload(`test-${Date.now()}.png`, picture.content)
        return withFiles(result, [{ file_id, see: picture.see }])
    }
    const answer = await desktop.appToolCall({ appId, agentId: ctx.agentId, topicId: ctx.topicId, tool, args })
    const files: ClientResultFile[] = []
    for (const file of answer.files) {
        try {
            files.push({ file_id: await upload(file.name, file.content) })
        } catch (err) {
            console.warn(`app: ${file.name} was not uploaded`, err)
        }
    }
    return files.length ? withFiles(answer.result, files) : answer.result
}

export function appToolRegistrations(appId: string, declared: AppTools): ClientToolRegistration[] {
    return declared.tools.map((definition) => ({
        definition: definition as ClientToolDefinition,
        handle: (args, ctx) => handle(appId, definition.name, args, ctx),
        placement: 'trail' as const,
    }))
}
