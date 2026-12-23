import { beforeEach, describe, expect, it, vi } from 'vitest'
import { runTestTool } from '../clientTools/appTest'
import { showApp, stopTest, useTestRuns } from './testRun'

vi.mock('../../api/endpoints/apps', () => ({
    startAppTest: vi.fn(async () => ({ path: '/ui-frames/t/', version: 2, staged: true })),
    stopAppTest: vi.fn(async () => null),
}))
vi.mock('../../api/transport', () => ({ transport: {} }))

const status = async (tool: string, args: Record<string, unknown> = {}) =>
    ((await runTestTool('ap_1', tool, args)).result as { status: string; reason?: string })

/** Open a test as the app's frame would come up: attached, ready, answering every message. */
async function opened() {
    const answer = status('test_open')
    await vi.waitFor(() => expect(useTestRuns.getState().runs.ap_1).toBeDefined())
    const run = useTestRuns.getState().runs.ap_1
    run.attach(
        (body) => run.result(body.id as number, { ok: true, value: { done: true }, error: '' }),
        () => null
    )
    run.ready()
    return answer
}

beforeEach(() => useTestRuns.setState({ shown: {}, runs: {}, stopped: {} }))

describe('a test run', () => {
    it('needs the app on screen', async () => {
        expect((await status('test_open')).status).toBe('unavailable')
    })

    it('passes the driver to the page until the person stops it', async () => {
        showApp('ap_1')
        expect((await opened()).status).toBe('ok')
        expect((await status('test_act', { action: 'click', ref: 'e1' })).status).toBe('ok')
        stopTest('ap_1')
        expect(await status('test_act', { action: 'click', ref: 'e1' })).toEqual({
            status: 'unavailable',
            reason: 'the person stopped the test',
        })
    })

    it('ends when the app leaves the screen', async () => {
        const leave = showApp('ap_1')
        await opened()
        leave()
        expect((await status('test_read')).status).toBe('unavailable')
    })
})
