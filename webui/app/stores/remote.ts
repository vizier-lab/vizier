// Remote mode: this computer lends the tools marked for it to the conversation's other devices.
//
// Two halves share the `client_host` frames. `hosted` is what this window lends; only the desktop
// app's main window ever fills it. `seen` is what any device knows of the computer that hosts a
// conversation it has open.

import { create } from 'zustand'
import type { ClientHost, ClientHostRequest } from '../api/frames'
import { transport } from '../api/transport'
import { remoteTools } from '../lib/clientTools'
import { cancelLentCalls } from '../lib/clientTools/running'
import { useAgentAccess } from './agentAccess'
import { isIsland } from './companion'
import { topicKey, useConnection } from './connection'

/** The server counts a host as gone 45 s after its last beat, so two may be lost. */
const BEAT_MS = 15_000
const ANSWER_MS = 10_000
/** How long ending waits for the server to say it heard, before the app goes on. */
const OFF_MS = 1_000

export interface Hosted {
    state: 'turning_on' | 'on' | 'reconnecting'
    name: string
    lends: string[]
}

export interface SeenHost {
    host_id: string
    name: string
    lends: string[]
    connected: boolean
}

export type TurnOnResult =
    | { ok: true }
    /** `taken`: another computer has the conversation; ask before replacing it. */
    | { ok: false; reason: 'taken' | 'no_tools' | 'offline' | 'refused'; message?: string }

type RemoteStore = {
    /** This computer, once the app has said who it is; null in a browser and in the island. */
    me: { host_id: string; name: string } | null
    hosted: Record<string, Hosted>
    seen: Record<string, SeenHost>
    /** Why the computer may go to sleep while it hosts, when the system refused to stay awake. */
    sleepReason: string | null
    turnOn: (agentId: string, topicId: string, replace?: boolean) => Promise<TurnOnResult>
    /** Resolves once the server knows, or after a second. */
    turnOff: (agentId: string, topicId: string) => Promise<void>
    turnOffAll: () => Promise<void>
}

type Chat = { agentId: string; topicId: string }

const chats = new Map<string, Chat>()
/** What each hosted conversation last lent, so a change of what the app allows is noticed. */
const lentNow = new Map<string, string>()
const turningOn = new Map<string, (result: TurnOnResult) => void>()
const turningOff = new Map<string, () => void>()
const staleTimers = new Map<string, ReturnType<typeof setTimeout>>()
const endedListeners = new Set<(agentId: string, topicId: string) => void>()

let beat: ReturnType<typeof setInterval> | null = null
let identity: Promise<RemoteStore['me']> | null = null

const without = <T,>(record: Record<string, T>, key: string) => {
    const { [key]: _gone, ...rest } = record
    return rest
}

function whoAmI() {
    const remote = isIsland ? undefined : transport.desktop?.remote
    if (!remote) return Promise.resolve(null)
    identity ??= remote.host().then(
        (me) => {
            useRemote.setState({ me })
            return me
        },
        () => {
            // An older shell without remote mode, or one that is still starting.
            identity = null
            return null
        }
    )
    return identity
}

const send = (chat: Chat, request: ClientHostRequest['client_host']) =>
    useConnection.getState().send(chat.agentId, chat.topicId, { client_host: request })

const fingerprint = (lent: ReturnType<typeof remoteTools>) => JSON.stringify([lent.lends, lent.client_tools])

function sendOn(chat: Chat, me: NonNullable<RemoteStore['me']>, lent: ReturnType<typeof remoteTools>, replace: boolean) {
    lentNow.set(topicKey(chat.agentId, chat.topicId), fingerprint(lent))
    return send(chat, { on: { ...me, ...lent, replace } })
}

/** `on` again for a conversation that is hosted already. */
function lendAgain(key: string) {
    const { me, hosted } = useRemote.getState()
    const chat = chats.get(key)
    if (!me || !chat || !hosted[key]) return
    const lent = remoteTools(chat.agentId, key)
    if (!lent.client_tools.length) {
        void useRemote.getState().turnOff(chat.agentId, chat.topicId)
        return
    }
    if (sendOn(chat, me, lent, false)) patch(key, { lends: lent.lends })
}

function patch(key: string, change: Partial<Hosted>) {
    useRemote.setState((s) => (s.hosted[key] ? { hosted: { ...s.hosted, [key]: { ...s.hosted[key], ...change } } } : s))
}

/** Stop lending a conversation's tools at once, whatever the server says of it later. */
function stopLending(key: string) {
    useRemote.setState((s) => (s.hosted[key] ? { hosted: without(s.hosted, key) } : s))
    lentNow.delete(key)
    cancelLentCalls(key)
}

/** The conversation is no longer held open for other devices. */
function ended(key: string) {
    const chat = chats.get(key)
    chats.delete(key)
    if (chat) endedListeners.forEach((listener) => listener(chat.agentId, chat.topicId))
}

function settleOn(key: string, result: TurnOnResult) {
    const settle = turningOn.get(key)
    turningOn.delete(key)
    settle?.(result)
}

export const useRemote = create<RemoteStore>()((set, get) => ({
    me: null,
    hosted: {},
    seen: {},
    sleepReason: null,

    turnOn: async (agentId, topicId, replace = false) => {
        const key = topicKey(agentId, topicId)
        const me = await whoAmI()
        if (!me) return { ok: false, reason: 'refused' }
        if (get().hosted[key]) return { ok: true }
        const lent = remoteTools(agentId, key)
        if (!lent.client_tools.length) return { ok: false, reason: 'no_tools' }
        const chat = { agentId, topicId }
        chats.set(key, chat)
        set((s) => ({ hosted: { ...s.hosted, [key]: { state: 'turning_on', name: me.name, lends: lent.lends } } }))
        const result = await new Promise<TurnOnResult>((resolve) => {
            const late = setTimeout(() => settleOn(key, { ok: false, reason: 'offline' }), ANSWER_MS)
            turningOn.set(key, (answer) => {
                clearTimeout(late)
                resolve(answer)
            })
            if (!sendOn(chat, me, lent, replace)) settleOn(key, { ok: false, reason: 'offline' })
        })
        if (!result.ok && get().hosted[key]?.state === 'turning_on') {
            stopLending(key)
            // The server may have heard it without the answer reaching this window.
            if (result.reason === 'offline') send(chat, { off: { host_id: me.host_id } })
            ended(key)
        }
        return result
    },

    turnOff: async (agentId, topicId) => {
        const key = topicKey(agentId, topicId)
        const { me, hosted } = get()
        if (!me || !hosted[key]) return
        // Refused here first: the person said stop, and the server may take a moment.
        stopLending(key)
        settleOn(key, { ok: false, reason: 'refused' })
        await new Promise<void>((resolve) => {
            const done = () => {
                clearTimeout(late)
                turningOff.delete(key)
                resolve()
            }
            const late = setTimeout(done, OFF_MS)
            turningOff.set(key, done)
            if (!send({ agentId, topicId }, { off: { host_id: me.host_id } })) done()
        })
        // Turned on again in the meantime, it is still held.
        if (!get().hosted[key]) ended(key)
    },

    turnOffAll: async () => {
        await Promise.all(
            Object.keys(get().hosted).map((key) => {
                const chat = chats.get(key)
                return chat && get().turnOff(chat.agentId, chat.topicId)
            })
        )
    },
}))

/** This window lends its tools to the conversation. */
export const isHosting = (agentId: string, topicId: string) => !!useRemote.getState().hosted[topicKey(agentId, topicId)]

/** The conversation's socket has to stay: it lends tools, or the server is being told it stops. */
export const holdsSocket = (agentId: string, topicId: string) =>
    isHosting(agentId, topicId) || turningOff.has(topicKey(agentId, topicId))

/** Called when a conversation stops being held open. */
export function onRemoteEnded(listener: (agentId: string, topicId: string) => void) {
    endedListeners.add(listener)
    return () => void endedListeners.delete(listener)
}

/** A `client_host` frame of an open conversation. */
export function remoteFrame(agentId: string, topicId: string, host: ClientHost) {
    const key = topicKey(agentId, topicId)
    note(key, host)
    const { me } = useRemote.getState()
    if (!me) {
        // Who this computer is decides whether the record is one it left behind.
        void whoAmI().then((now) => now && own(key, { agentId, topicId }, host, now.host_id))
        return
    }
    own(key, { agentId, topicId }, host, me.host_id)
}

/** What the frame means for this computer, if it hosts the conversation or once did. */
function own(key: string, chat: Chat, host: ClientHost, mine: string) {
    const hosted = useRemote.getState().hosted[key]
    if (host.host_id !== mine) {
        // Another computer's state that was on its way while this one takes over is not an answer.
        if (hosted && hosted.state !== 'turning_on' && host.state !== 'off') {
            stopLending(key)
            ended(key)
        }
        return
    }
    if (host.state === 'off') {
        const heard = turningOff.get(key)
        if (heard) heard()
        else if (hosted?.state === 'on') {
            stopLending(key)
            ended(key)
        }
        return
    }
    if (turningOff.has(key)) return
    if (!hosted) {
        // Left from a run of the app that ended without saying so.
        send(chat, { off: { host_id: mine } })
        return
    }
    if (host.state === 'connected') {
        patch(key, { state: 'on' })
        settleOn(key, { ok: true })
    }
}

function note(key: string, host: ClientHost) {
    clearTimeout(staleTimers.get(key))
    staleTimers.delete(key)
    if (host.state === 'off') {
        useRemote.setState((s) => (s.seen[key]?.host_id === host.host_id ? { seen: without(s.seen, key) } : s))
        return
    }
    const connected = host.state === 'connected'
    const { host_id, name, lends } = host
    useRemote.setState((s) => ({ seen: { ...s.seen, [key]: { host_id, name, lends, connected } } }))
    if (connected && host.fresh_ms) staleTimers.set(key, setTimeout(() => markOffline(key), host.fresh_ms))
}

function markOffline(key: string) {
    staleTimers.delete(key)
    useRemote.setState((s) => (s.seen[key] ? { seen: { ...s.seen, [key]: { ...s.seen[key], connected: false } } } : s))
}

const HOST_CODES = new Set(['host_forbidden', 'host_taken', 'host_unknown', 'host_failed', 'invalid_host'])

/** A `client_error` of a conversation. True when it answered remote mode and is dealt with. */
export function remoteError(agentId: string, topicId: string, error: { code: string; message: string }): boolean {
    const key = topicKey(agentId, topicId)
    if (turningOn.has(key) && (HOST_CODES.has(error.code) || error.code.startsWith('invalid_client_'))) {
        settleOn(key, { ok: false, reason: error.code === 'host_taken' ? 'taken' : 'refused', message: error.message })
        return true
    }
    if (!HOST_CODES.has(error.code)) return false
    if (error.code === 'host_unknown') lendAgain(key)
    else if (error.code !== 'host_failed' && isHosting(agentId, topicId)) {
        // The next beat tries again after a failure of the server's own; the others are final.
        stopLending(key)
        ended(key)
    }
    return true
}

/** The conversation's socket is back: the server lends through the connection named in `on`. */
export function remoteReconnected(agentId: string, topicId: string) {
    lendAgain(topicKey(agentId, topicId))
}

/** The conversation was closed and forgotten. */
export function forgetRemote(agentId: string, topicId: string) {
    const key = topicKey(agentId, topicId)
    clearTimeout(staleTimers.get(key))
    staleTimers.delete(key)
    useRemote.setState((s) => (s.seen[key] ? { seen: without(s.seen, key) } : s))
    stopLending(key)
    chats.delete(key)
    settleOn(key, { ok: false, reason: 'offline' })
}

// The beat, and what the app is told of the hosting: it stays awake, and asks before it quits.
useRemote.subscribe((state, before) => {
    if (state.hosted === before.hosted) return
    const count = Object.keys(state.hosted).length
    if (count === Object.keys(before.hosted).length) return
    const remote = transport.desktop?.remote
    void remote?.hosting(count).catch(() => {})
    if (count && !beat) {
        beat = setInterval(beatAll, BEAT_MS)
        void remote?.awake(true).then(
            ({ held, reason }) => useRemote.setState({ sleepReason: held ? null : (reason ?? 'the system refused') }),
            () => {}
        )
    } else if (!count && beat) {
        clearInterval(beat)
        beat = null
        useRemote.setState({ sleepReason: null })
        void remote?.awake(false).catch(() => {})
    }
})

function beatAll() {
    const { me, hosted } = useRemote.getState()
    if (!me) return
    for (const [key, { state }] of Object.entries(hosted)) {
        const chat = chats.get(key)
        if (chat && state !== 'turning_on') send(chat, { beat: { host_id: me.host_id } })
    }
}

useConnection.subscribe((state, before) => {
    if (state.state === before.state) return
    for (const [key, { state: now }] of Object.entries(useRemote.getState().hosted)) {
        if (now === 'on' && state.state[key] !== 'open') patch(key, { state: 'reconnecting' })
    }
})

/** Lends what a conversation offers now, where that is not what it lent before. */
export function offerChanged(key: string) {
    const chat = chats.get(key)
    if (chat && useRemote.getState().hosted[key] && lentNow.get(key) !== fingerprint(remoteTools(chat.agentId, key))) lendAgain(key)
}

// What the person turned off, or on, in the app is lent that much less, or more, at once.
useAgentAccess.subscribe(() => Object.keys(useRemote.getState().hosted).forEach(offerChanged))

// A reload forgets what this window lent, so the other devices are told now.
if (typeof window !== 'undefined') window.addEventListener('pagehide', () => void useRemote.getState().turnOffAll())
