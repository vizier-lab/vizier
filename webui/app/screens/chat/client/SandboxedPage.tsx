// The one host of an agent page's frame: in a
// reply, full screen, and (in verify mode) off-screen while a new version is checked.
//
// The frame is not built here. It is a document of its own, served at a ticket URL
// (the `ui-frames/{ticket}` route) with its own policy, which sandboxes it (an opaque origin, no
// network from script) whatever this element says. `srcdoc` would inherit the desktop app's CSP,
// which runs no inline script. The frame's runtime (`app/kit/runtime.ts`) talks only through
// `postMessage`, and every rule a page must not get around is enforced here (`lib/uiPage/host.ts`).

import { useEffect, useRef, useState, type CSSProperties } from 'react'
import { uiFrameTicket } from '../../../api/endpoints/chat'
import { onAppData } from '../../../lib/apps/events'
import { transport } from '../../../api/transport'
import type { AppSidebarEvent } from '@vizier/design'
import type { PageTools } from '../../../lib/apps/pageTools'
import type { TestRun } from '../../../lib/apps/testRun'
import { SendGate, StateCoalescer, UNRESPONSIVE_MS, parseFrameMessage, themeTokens, toFrame, type Problem } from '../../../lib/uiPage/host'
import { BEATS_TO_CLEAR, clearMounting, markMounting } from '../../../lib/uiPage/mounting'
import { useAppearanceKey } from '../../../lib/useDark'
import { topicKey } from '../../../stores/connection'

const INITIAL_HEIGHT = 120
/** A page that has not described a sidebar this long after it started has none. */
const SIDEBAR_WAIT_MS = 3_000
/** The shortest a page's frame gets in a reply, so a page that reports no height stays visible. */
const MIN_HEIGHT = 48

/** What an app's frame has that a page in a reply does not. */
export type AppHost = {
    appId: string
    /** The ticket of a version of the app; it replaces the conversation's page ticket. */
    ticket: (version: number) => Promise<{ path: string }>
    /** One query of the app's database, under the server's page limits. */
    query: (sql: string, params: unknown[], mode: 'read' | 'write') => Promise<unknown>
    /** Send a message to the app's open conversation, the person having acted at `gestureAt`. */
    send: (topic: string, text: string, files: string[], gestureAt: number) => Promise<unknown>
    upload: (topic: string, name: string, bytes: ArrayBuffer) => Promise<unknown>
    files: (topic: string, op: 'list' | 'keep' | 'share', file: string) => Promise<unknown>
    /** Where the driver's calls to the page's tools meet the frame. */
    tools: PageTools
    /** The sidebar the page describes, drawn by the window. */
    sidebar: {
        /** Returns what was left out, and why. */
        set: (value: unknown) => string[]
        attach: (send: (event: AppSidebarEvent) => void) => () => void
    }
    /** Set for a test run's frame: the driver reads and presses the page through it. */
    test?: TestRun
}

export type SandboxedPageProps = {
    agentId: string
    topicId: string
    channel?: string
    pageId: string
    version: number
    title: string
    /** `chat` draws the page; `verify` mounts it off-screen to watch it for problems. */
    mode?: 'chat' | 'verify'
    /** The page's state as it is saved now; a change from elsewhere (another tab) is posted in. */
    state?: unknown
    /** Fill the parent's height (full screen) instead of following the page's own height. */
    fill?: boolean
    /** The tallest the frame grows in a reply, in px. */
    maxHeight?: number
    onProblem?: (problem: Problem) => void
    /** The page asked to save its state (already coalesced). */
    onSaveState?: (value: unknown) => void
    /** The page sent a message as the person's turn (already gated). */
    onSend?: (text: string, data: unknown) => void
    /** A conversation file by name, as a `data:` URL. */
    resolveFile?: (name: string) => Promise<string>
    /** The frame's runtime said it is running. */
    onReady?: () => void
    /** Set for an app's frame. */
    app?: AppHost
    className?: string
    style?: CSSProperties
}

export function SandboxedPage(props: SandboxedPageProps) {
    const { agentId, topicId, channel, pageId, version, title, mode = 'chat', fill = false, app } = props
    // An app's frame belongs to the app, not to a conversation: opening another one beside it
    // tells the page, and does not reload it.
    const holder = app ? `app:${app.appId}` : `${agentId}/${channel ?? ''}/${topicId}`
    const frameRef = useRef<HTMLIFrameElement>(null)
    const [src, setSrc] = useState<string | null>(null)
    const [failed, setFailed] = useState<string | null>(null)
    const [height, setHeight] = useState(INITIAL_HEIGHT)
    const appearance = useAppearanceKey()

    // The latest callbacks and state without re-running the effects that hold the listeners.
    const latest = useRef(props)
    latest.current = props
    const gate = useRef(new SendGate())
    const ready = useRef(false)
    const lastBeat = useRef(0)
    const reportedHang = useRef(false)
    const frameHas = useRef<string | null>(null)
    const beats = useRef(0)
    /** Whether this run of an app's page has described its sidebar. */
    const describedSidebar = useRef(false)
    /** Whether the frame is on screen: a browser slows the timers of a frame out of view, so its
     * heartbeat is not evidence of a hang then. */
    const onScreen = useRef(true)

    // A ticket per mount: it lasts ten minutes and grants only this version.
    useEffect(() => {
        let cancelled = false
        setSrc(null)
        setFailed(null)
        ready.current = false
        reportedHang.current = false
        describedSidebar.current = false
        const { app: host } = latest.current
        ;(host ? host.ticket(version) : uiFrameTicket(agentId, topicId, pageId, version, channel))
            .then((ticket) => {
                if (cancelled) return
                // Marked before the frame loads, so a version that freezes the tab is paused
                // after the reload; unmarked once it has beaten a few times.
                beats.current = 0
                markMounting(pageId, version, topicKey(agentId, topicId))
                setSrc(host ? transport.appFrameUrl(ticket.path) : transport.frameUrl(ticket.path))
            })
            .catch((e: unknown) => {
                if (cancelled) return
                const message = e instanceof Error ? e.message : String(e)
                setFailed(message)
                latest.current.onProblem?.({ kind: 'kit', message: `The page could not be opened: ${message}`, source: 'kit' })
            })
        return () => {
            cancelled = true
            clearMounting(pageId, version)
        }
    }, [holder, pageId, version]) // eslint-disable-line react-hooks/exhaustive-deps

    const post = (type: string, body: Record<string, unknown> = {}) =>
        frameRef.current?.contentWindow?.postMessage(toFrame(type, body), '*')

    const postTheme = () => {
        const style = getComputedStyle(document.documentElement)
        const dark = document.documentElement.getAttribute('data-theme')
            ? document.documentElement.getAttribute('data-theme') === 'dark'
            : matchMedia('(prefers-color-scheme: dark)').matches
        post('theme', { tokens: themeTokens(style), dark })
    }
    const postThemeRef = useRef(postTheme)
    postThemeRef.current = postTheme
    useEffect(() => {
        if (ready.current) postThemeRef.current()
    }, [appearance])

    // A click inside the frame moves focus into it, which this window sees as its own blur.
    useEffect(() => {
        const onBlur = () =>
            setTimeout(() => {
                if (document.activeElement === frameRef.current) gate.current.interacted(Date.now())
            }, 0)
        window.addEventListener('blur', onBlur)
        return () => window.removeEventListener('blur', onBlur)
    }, [])

    useEffect(() => {
        const coalescer = new StateCoalescer((value) => {
            frameHas.current = JSON.stringify(value ?? null)
            latest.current.onSaveState?.(value)
        })
        let sidebarWait: ReturnType<typeof setTimeout> | undefined
        const onMessage = (event: MessageEvent) => {
            if (!frameRef.current || event.source !== frameRef.current.contentWindow) return
            const message = parseFrameMessage(event.data)
            if (!message) return
            switch (message.type) {
                case 'ready':
                    ready.current = true
                    lastBeat.current = Date.now()
                    frameHas.current = JSON.stringify(latest.current.state ?? null)
                    postThemeRef.current()
                    // The ticket was cut before the person moved on, if they did.
                    if (latest.current.app) post('conversation', { id: latest.current.topicId })
                    latest.current.onReady?.()
                    latest.current.app?.test?.ready()
                    clearTimeout(sidebarWait)
                    sidebarWait = setTimeout(() => {
                        if (!describedSidebar.current && latest.current.mode !== 'verify') latest.current.app?.sidebar.set(null)
                    }, SIDEBAR_WAIT_MS)
                    return
                case 'sidebar.set': {
                    if (latest.current.mode === 'verify') return
                    describedSidebar.current = true
                    for (const text of latest.current.app?.sidebar.set(message.value) ?? []) {
                        const problem: Problem = { kind: 'kit', message: text, source: 'kit' }
                        latest.current.onProblem?.(problem)
                        latest.current.app?.test?.problem(problem)
                    }
                    return
                }
                case 'heartbeat':
                    lastBeat.current = Date.now()
                    if (++beats.current === BEATS_TO_CLEAR) clearMounting(latest.current.pageId, latest.current.version)
                    return
                case 'height':
                    setHeight(Math.max(MIN_HEIGHT, message.px))
                    return
                case 'problem':
                    latest.current.onProblem?.(message.problem)
                    latest.current.app?.test?.problem(message.problem)
                    return
                case 'state.set':
                    coalescer.push(message.value)
                    return
                case 'send': {
                    const refused = gate.current.check(Date.now(), document.activeElement === frameRef.current)
                    if (refused || !message.text || !latest.current.onSend) {
                        post('reply', { id: message.id, ok: false, error: refused ?? (message.text ? 'not_available' : 'empty') })
                        return
                    }
                    latest.current.onSend(message.text, message.data)
                    post('reply', { id: message.id, ok: true })
                    return
                }
                case 'db': {
                    const host = latest.current.app
                    if (!host) {
                        post('reply', { id: message.id, ok: false, error: 'not_available' })
                        return
                    }
                    // A version being checked must not change the person's data.
                    if (latest.current.mode === 'verify' && message.mode === 'write') {
                        post('reply', { id: message.id, ok: true, value: { columns: [], rows: [], changes: 0 } })
                        return
                    }
                    host.query(message.sql, message.params, message.mode).then(
                        (value) => post('reply', { id: message.id, ok: true, value }),
                        (e: unknown) =>
                            post('reply', {
                                id: message.id,
                                ok: false,
                                error: e instanceof Error ? e.message : String(e),
                                status: (e as { code?: string })?.code,
                            })
                    )
                    return
                }
                case 'toolsReady':
                    if (latest.current.mode !== 'verify') latest.current.app?.tools.ready(message.names)
                    return
                case 'toolResult':
                    latest.current.app?.tools.result(
                        message.id,
                        message.ok ? { ok: true, value: message.value } : { ok: false, error: message.error }
                    )
                    return
                case 'driveResult':
                    latest.current.app?.test?.result(message.id, message)
                    return
                case 'chat':
                case 'upload':
                case 'appFiles': {
                    const host = latest.current.app
                    const answer = (work: Promise<unknown>) =>
                        work.then(
                            (value) => post('reply', { id: message.id, ok: true, value }),
                            (e: unknown) =>
                                post('reply', {
                                    id: message.id,
                                    ok: false,
                                    error: e instanceof Error ? e.message : String(e),
                                    status: (e as { code?: string })?.code,
                                })
                        )
                    if (!host) {
                        post('reply', { id: message.id, ok: false, error: 'not_available' })
                        return
                    }
                    const listing = message.type === 'appFiles' && message.op === 'list'
                    // A version being checked sends nothing and changes no file.
                    if (latest.current.mode === 'verify' && !listing) {
                        post('reply', { id: message.id, ok: true, value: null })
                        return
                    }
                    const topic = latest.current.topicId
                    if (message.type === 'upload') answer(host.upload(topic, message.name, message.bytes))
                    else if (message.type === 'appFiles') answer(host.files(topic, message.op, message.file))
                    else {
                        // The person's own press or key, as for a message from a page in a reply.
                        const now = Date.now()
                        const focused = document.activeElement === frameRef.current
                        // A test run only records, and its presses are not the person's.
                        const refused = host.test ? null : gate.current.check(now, focused)
                        if (refused || !message.text) {
                            const status = refused === 'no_interaction' ? 'no_gesture' : (refused ?? 'empty')
                            post('reply', { id: message.id, ok: false, error: status, status })
                            return
                        }
                        const acted = focused ? now : gate.current.interactedAt
                        answer(host.send(topic, message.text, message.files, acted).then(() => null))
                    }
                    return
                }
                case 'files.url': {
                    const resolve = latest.current.resolveFile
                    if (!resolve) {
                        post('reply', { id: message.id, ok: false, error: 'not_available' })
                        return
                    }
                    resolve(message.name).then(
                        (url) => post('reply', { id: message.id, ok: true, value: url }),
                        (e: unknown) => post('reply', { id: message.id, ok: false, error: e instanceof Error ? e.message : String(e) })
                    )
                    return
                }
            }
        }
        window.addEventListener('message', onMessage)
        // The page on screen answers the driver's tools; one being checked never does.
        const detachTools =
            latest.current.mode === 'verify'
                ? undefined
                : latest.current.app?.tools.attach((call) => post('tool.call', call))
        // Using the sidebar is the person's press, as one in the page is.
        const detachSidebar =
            latest.current.mode === 'verify'
                ? undefined
                : latest.current.app?.sidebar.attach((used) => {
                      gate.current.interacted(Date.now())
                      post('sidebar.event', { event: used })
                  })
        const detachDrive = latest.current.app?.test?.attach(
            (body) => post('drive', body),
            () => frameRef.current
        )
        // Silence after the page said it runs is a hang: its main thread is stuck. Only
        // while it is on screen in a visible tab (or being checked): a browser throttles the
        // timers of a frame out of view, which would read as a hang.
        const watchdog = setInterval(() => {
            if (!ready.current || reportedHang.current) return
            if (latest.current.mode !== 'verify' && (!onScreen.current || document.hidden)) {
                lastBeat.current = Date.now()
                return
            }
            if (Date.now() - lastBeat.current > UNRESPONSIVE_MS) {
                reportedHang.current = true
                latest.current.onProblem?.({ kind: 'unresponsive', message: 'The page stopped responding.', source: 'page' })
            }
        }, UNRESPONSIVE_MS / 2)
        return () => {
            window.removeEventListener('message', onMessage)
            detachTools?.()
            detachDrive?.()
            detachSidebar?.()
            clearTimeout(sidebarWait)
            clearInterval(watchdog)
            coalescer.dispose()
        }
    }, [])

    useEffect(() => {
        const frame = frameRef.current
        if (!frame || typeof IntersectionObserver === 'undefined') return
        const observer = new IntersectionObserver(([entry]) => {
            onScreen.current = entry.isIntersecting
            // Back in view: the beats it missed while throttled are not a hang.
            if (entry.isIntersecting) lastBeat.current = Date.now()
        })
        observer.observe(frame)
        return () => observer.disconnect()
    }, [src])

    useEffect(() => {
        if (ready.current && app) post('conversation', { id: topicId })
    }, [topicId]) // eslint-disable-line react-hooks/exhaustive-deps

    // Writes by the page, the driver or a function: the page reads again what it shows.
    const appId = app?.appId
    useEffect(() => {
        if (!appId) return
        return onAppData(appId, (tables) => post('db.changed', { tables }))
    }, [appId]) // eslint-disable-line react-hooks/exhaustive-deps

    // State saved elsewhere is posted in; the echo of this frame's own save is not.
    useEffect(() => {
        // `undefined` is "nothing heard", not a state: the frame booted with the saved one.
        if (!ready.current || props.state === undefined) return
        const serialised = JSON.stringify(props.state ?? null)
        if (serialised === frameHas.current) return
        frameHas.current = serialised
        post('state', { value: props.state ?? null })
    }, [props.state])

    if (failed) {
        if (mode === 'verify') return null
        return (
            <div role="alert" className="px-12 py-10 type-ui text-failed-text">
                This page could not be opened: {failed}
            </div>
        )
    }

    const verify = mode === 'verify'
    const frameStyle: CSSProperties = verify
        ? { position: 'fixed', left: -20000, top: 0, width: 1024, height: 768, border: 0, visibility: 'hidden' }
        : {
              display: 'block',
              border: 0,
              width: '100%',
              background: 'transparent',
              flex: fill ? '1 1 0' : undefined,
              minHeight: fill ? 0 : undefined,
              height: fill ? undefined : `${Math.min(height, props.maxHeight ?? Math.round(window.innerHeight * 0.8))}px`,
              transition: fill ? undefined : 'height var(--vz-duration-slow) var(--vz-ease-standard)',
          }

    return src ? (
        <iframe
            ref={frameRef}
            title={title}
            src={src}
            referrerPolicy="no-referrer"
            aria-hidden={verify || undefined}
            tabIndex={verify ? -1 : undefined}
            className={props.className}
            style={{ ...frameStyle, ...props.style }}
        />
    ) : (
        <div aria-busy="true" style={verify ? { display: 'none' } : { height: INITIAL_HEIGHT }} />
    )
}
