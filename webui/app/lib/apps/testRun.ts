// A test run of an app, as the window holds it: the frame shows the copy, and the driver's test
// tools reach the page through here. Only an app on screen can be tested, and the person can stop it.

import { create } from 'zustand'
import { startAppTest, stopAppTest, type AppTest } from '../../api/endpoints/apps'
import type { Problem } from '../uiPage/host'

const READY_MS = 10_000
const ANSWER_MS = 25_000
const MAX_KEPT = 50

type Post = (body: Record<string, unknown>) => void
type Answer = { ok: boolean; value: unknown; error: string }

export class TestRun {
    readonly problems: Problem[] = []
    readonly sends: string[] = []
    private post: Post | null = null
    private frame: () => HTMLIFrameElement | null = () => null
    private waiting = new Map<number, (answer: Answer) => void>()
    private next = 1
    private markReady!: () => void
    private loaded = new Promise<void>((resolve) => (this.markReady = resolve))

    constructor(readonly test: AppTest) {}

    attach(post: Post, frame: () => HTMLIFrameElement | null): () => void {
        this.post = post
        this.frame = frame
        return () => {
            this.post = null
        }
    }

    ready() {
        this.markReady()
    }

    problem(problem: Problem) {
        if (this.problems.length < MAX_KEPT) this.problems.push(problem)
    }

    sent(text: string) {
        if (this.sends.length < MAX_KEPT) this.sends.push(text)
    }

    /** Whether the page came up in time. */
    started(): Promise<boolean> {
        return Promise.race([
            this.loaded.then(() => true),
            new Promise<boolean>((resolve) => setTimeout(() => resolve(false), READY_MS)),
        ])
    }

    drive(action: string, args: Record<string, unknown>): Promise<Answer> {
        const post = this.post
        if (!post) return Promise.resolve({ ok: false, value: null, error: 'the page is not on screen' })
        const id = this.next++
        return new Promise((resolve) => {
            const timer = setTimeout(() => this.result(id, { ok: false, value: null, error: 'the page did not answer' }), ANSWER_MS)
            this.waiting.set(id, (answer) => {
                clearTimeout(timer)
                resolve(answer)
            })
            post({ id, action, args })
        })
    }

    result(id: number, answer: Answer) {
        this.waiting.get(id)?.(answer)
        this.waiting.delete(id)
    }

    /** Where the frame is in the window. */
    rect() {
        const box = this.frame()?.getBoundingClientRect()
        return box && box.width > 0 && box.height > 0 ? { x: box.x, y: box.y, width: box.width, height: box.height } : null
    }
}

type State = {
    /** The apps whose panel is on screen. */
    shown: Record<string, true>
    runs: Record<string, TestRun>
    /** Apps being pictured, whose floating controls are hidden meanwhile. */
    capturing: Record<string, true>
    /** Apps whose test the person stopped, until the driver opens another. */
    stopped: Record<string, true>
}

export const useTestRuns = create<State>(() => ({ shown: {}, runs: {}, capturing: {}, stopped: {} }))

const without = <T,>(map: Record<string, T>, key: string) => {
    const rest = { ...map }
    delete rest[key]
    return rest
}

const end = async (appId: string) => {
    if (!useTestRuns.getState().runs[appId]) return
    useTestRuns.setState((s) => ({ runs: without(s.runs, appId) }))
    await stopAppTest(appId).catch((e: unknown) => console.warn('app: the test copy was not removed', e))
}

/** The app's panel came on screen; the returned function says it left, which ends a test. */
export function showApp(appId: string): () => void {
    useTestRuns.setState((s) => ({ shown: { ...s.shown, [appId]: true } }))
    return () => {
        useTestRuns.setState((s) => ({ shown: without(s.shown, appId) }))
        void end(appId)
    }
}

// Two frames, so the change is on screen; the timer covers a window that draws none.
const painted = () =>
    new Promise<void>((resolve) => {
        requestAnimationFrame(() => requestAnimationFrame(() => resolve()))
        setTimeout(resolve, 100)
    })

/** Take a picture of the app with nothing of the window's floating over it. */
export async function unobstructed<T>(appId: string, take: () => Promise<T>): Promise<T> {
    useTestRuns.setState((s) => ({ capturing: { ...s.capturing, [appId]: true } }))
    try {
        await painted()
        return await take()
    } finally {
        useTestRuns.setState((s) => ({ capturing: without(s.capturing, appId) }))
    }
}

/** The person's Stop. */
export function stopTest(appId: string) {
    useTestRuns.setState((s) => ({ stopped: { ...s.stopped, [appId]: true } }))
    void end(appId)
}

export const closeTest = end

export async function openTest(appId: string): Promise<TestRun | null> {
    if (!useTestRuns.getState().shown[appId]) return null
    await end(appId)
    const run = new TestRun(await startAppTest(appId))
    useTestRuns.setState((s) => ({ runs: { ...s.runs, [appId]: run }, stopped: without(s.stopped, appId) }))
    return run
}

/** The run the driver may act on, or why there is none. */
export function currentTest(appId: string): TestRun | string {
    const { runs, stopped, shown } = useTestRuns.getState()
    if (runs[appId]) return runs[appId]
    if (stopped[appId]) return 'the person stopped the test'
    return shown[appId] ? 'no test is open; call app_test_open' : 'the app is not on screen'
}
