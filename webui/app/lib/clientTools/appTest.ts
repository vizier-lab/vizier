// The test tools of an app, which only the window can run: it holds the frame.

import { transport } from '../../api/transport'
import { closeTest, currentTest, openTest, unobstructed, type TestRun } from '../apps/testRun'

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

/** Run `tool`, one of the `test_` tools. */
export async function runTestTool(appId: string, tool: string, args: Record<string, unknown>): Promise<TestAnswer> {
    if (tool === 'test_open') return open(appId)
    const run = currentTest(appId)
    if (typeof run === 'string') return unavailable(run)
    switch (tool) {
        case 'test_close':
            await closeTest(appId)
            return { result: { status: 'ok' } }
        case 'test_errors':
            return { result: { status: 'ok', errors: run.problems, sent: run.sends } }
        case 'test_screenshot': {
            const rect = run.rect()
            const desktop = transport.desktop
            if (!rect || !desktop) return unavailable('the app is not on screen')
            const content = await unobstructed(appId, () => desktop.appTestPicture(rect))
            return { result: { status: 'ok' }, picture: { content, see: args.see !== false } }
        }
        default: {
            const answer = await run.drive(tool.slice('test_'.length), args)
            return {
                result: answer.ok
                    ? { status: 'ok', ...(answer.value as object) }
                    : { status: 'refused', reason: answer.error },
            }
        }
    }
}
