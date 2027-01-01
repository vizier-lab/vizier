// The test tools of an app, which only the window can run: it holds the frame.

import { transport } from '../../api/transport'
import { sidebarKey, sidebarOf, useAppSidebar } from '../../stores/appSidebar'
import { checkEvent } from '../apps/sidebar'
import { closeTest, currentTest, openTest, type TestRun } from '../apps/testRun'

export type TestAnswer = { result: unknown; picture?: { content: string; see: boolean } }

const unavailable = (reason: string): TestAnswer => ({ result: { status: 'unavailable', reason } })

async function open(appId: string): Promise<TestAnswer> {
    let run: TestRun | null
    try {
        run = await openTest(appId)
    } catch (e) {
        return { result: { status: (e as { code?: string }).code ?? 'invalid', reason: e instanceof Error ? e.message : String(e) } }
    }
    if (!run) return unavailable('the app is not on screen')
    const ready = await run.started()
    return {
        result: {
            status: ready ? 'ok' : 'not_ready',
            version: run.test.version,
            staged: run.test.staged,
            errors: run.problems.length,
        },
    }
}

/** Use the tested app's sidebar as the person would. */
function pressSidebar(appId: string, value: unknown): TestAnswer {
    const { entries } = useAppSidebar.getState()
    const key = sidebarKey(appId, true)
    const sidebar = sidebarOf(entries, key)
    const send = entries[key]?.send
    if (!sidebar || !send) return { result: { status: 'refused', reason: 'the tested app shows no sidebar' } }
    const event = checkEvent(sidebar, value)
    if (typeof event === 'string') return { result: { status: 'refused', reason: event } }
    send(event)
    return { result: { status: 'ok' } }
}

/** Run `tool`, one of the `test_` tools. */
export async function runTestTool(appId: string, tool: string, args: Record<string, unknown>): Promise<TestAnswer> {
    if (tool === 'test_open') return open(appId)
    const run = currentTest(appId)
    if (typeof run === 'string') return unavailable(run)
    if (tool === 'test_act' && args.action === 'sidebar') return pressSidebar(appId, args.event)
    switch (tool) {
        case 'test_close':
            await closeTest(appId)
            return { result: { status: 'ok' } }
        case 'test_errors':
            return { result: { status: 'ok', errors: run.problems, sent: run.sends } }
        case 'test_screenshot': {
            const rect = run.rect()
            if (!rect || !transport.desktop) return unavailable('the app is not on screen')
            const content = await transport.desktop.appTestPicture(rect)
            return { result: { status: 'ok' }, picture: { content, see: args.see !== false } }
        }
        default: {
            const answer = await run.drive(tool.slice('test_'.length), args)
            if (!answer.ok) return { result: { status: 'refused', reason: answer.error } }
            const sidebar = tool === 'test_read' ? sidebarOf(useAppSidebar.getState().entries, sidebarKey(appId, true)) : null
            return { result: { status: 'ok', ...(answer.value as object), ...(sidebar ? { sidebar } : {}) } }
        }
    }
}
