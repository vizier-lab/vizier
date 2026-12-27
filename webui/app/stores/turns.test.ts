import { beforeEach, describe, expect, it, vi } from 'vitest'
import * as chat from '../api/endpoints/chat'
import type { ChatMessage } from '../api/frames'
import { useTurns, whenClosed } from './turns'

const connect = vi.hoisted(() => vi.fn())
const disconnect = vi.hoisted(() => vi.fn())
const socket = vi.hoisted(() => vi.fn((_agent: string, _topic: string, _frame: object) => true))

vi.mock('../api/endpoints/chat', () => ({
    CHANNEL: 'vizier-webui',
    topicDetail: vi.fn(),
    topicFiles: vi.fn(async () => ({ items: [] })),
    topicHistory: vi.fn(),
    topicPrompts: vi.fn(async () => []),
    topicDetachedScripts: vi.fn(async () => []),
    topicSubagents: vi.fn(async () => []),
}))
vi.mock('../api/endpoints/apps', () => ({ appChannel: (id: string) => `app__${id}` }))
vi.mock('./connection', () => ({
    topicKey: (agentId: string, topicId: string) => `${agentId}/${topicId}`,
    useConnection: { getState: () => ({ open: connect, close: disconnect, send: socket }) },
}))
vi.mock('./agents', () => ({ useAgents: { getState: () => ({ refreshHealth: async () => {} }) } }))
vi.mock('./apps', () => ({ useApps: { getState: () => ({}) } }))
const signedOut = vi.hoisted(() => ({
    user: { username: 'me', user_id: 'me' } as { username: string; user_id: string } | null,
    notify: (_state: object, _before: object) => {},
}))
vi.mock('./session', () => ({
    useSession: {
        getState: () => ({ user: signedOut.user }),
        subscribe: (listener: (state: object, before: object) => void) => (signedOut.notify = listener),
    },
}))
vi.mock('./uiVerify', () => ({ useUiVerify: { getState: () => ({ add: () => {} }) } }))
const remote = vi.hoisted(() => ({
    hosted: new Set<string>(),
    ended: (_agent: string, _topic: string) => {},
    reconnected: vi.fn(),
    forget: vi.fn(),
}))
vi.mock('./remote', () => ({
    isHosting: (agent: string, topic: string) => remote.hosted.has(`${agent}/${topic}`),
    holdsSocket: (agent: string, topic: string) => remote.hosted.has(`${agent}/${topic}`),
    onRemoteEnded: (listener: (agent: string, topic: string) => void) => (remote.ended = listener),
    remoteFrame: vi.fn(),
    remoteError: vi.fn(() => false),
    remoteReconnected: remote.reconnected,
    forgetRemote: remote.forget,
}))
const handled = vi.hoisted(() => vi.fn())
vi.mock('../lib/clientTools', () => ({
    handleClientCall: handled,
    findClientTool: (category: string) => ({ definition: {}, device: { label: category, remote: category === 'browser' } }),
}))
vi.mock('../lib/liveVoice/control', () => ({ forwardLiveVoiceFrame: () => false, onLiveVoice: () => false }))
const spoken = vi.hoisted(() => vi.fn(async () => {}))
vi.mock('../lib/speech/device', () => ({ recordReply: spoken }))

// One conversation per test: what a person left waiting in one is kept until they come back.
let tests = 0
let topic = ''

const asked = (uid: string, text: string, timestamp: string): ChatMessage => ({
    uid,
    timestamp,
    vizier_session: { agent_id: 'oz', channel: 'app__a', topic },
    content: { Request: { timestamp, user: 'me', content: { chat: text } } },
})

const server = (thinking: boolean, history: ChatMessage[]) => {
    vi.mocked(chat.topicDetail).mockResolvedValue({ is_thinking: thinking } as never)
    vi.mocked(chat.topicHistory).mockResolvedValue(history)
}
const open = (channel = 'app__a') => useTurns.getState().open('oz', topic, channel)
const close = () => useTurns.getState().close('oz', topic)
const send = (text: string) => useTurns.getState().send('oz', topic, text)
const waiting = () => useTurns.getState().topics[`oz/${topic}`]?.queued.map((q) => q.text)

const first = asked('r1', 'first', '2026-10-23T10:00:00Z')

/** Leave as before a sign-out: the held connection goes too. */
const forget = () => {
    close()
    signedOut.notify({ user: null }, { user: { user_id: 'me' } })
}

/** A message sent while the agent was busy, in a conversation the person then left. */
async function sendAndLeave(text: string) {
    server(true, [first])
    await open()
    send(text)
    expect(waiting()).toEqual([text])
    forget()
}

beforeEach(() => {
    connect.mockClear()
    disconnect.mockClear()
    topic = `t${++tests}`
    useTurns.setState({ topics: {}, meta: {}, prompts: {} })
})

describe('a message waiting while its conversation is left', () => {
    it('is still shown waiting on the way back', async () => {
        await sendAndLeave('second')
        await open()
        expect(waiting()).toEqual(['second'])
    })

    it('survives leaving again before the conversation has loaded', async () => {
        await sendAndLeave('twice')
        const loading = open()
        close()
        await loading
        close()
        await open()
        expect(waiting()).toEqual(['twice'])
    })

    // The first message reaches this page only on the way back, stamped a moment before the second.
    it('is not taken for the message sent just before it', async () => {
        server(false, [])
        await open()
        send('first')
        send('second')
        forget()
        server(true, [asked('r1', 'first', new Date().toISOString())])
        await open()
        expect(waiting()).toEqual(['second'])
    })

    // "yes" said twice: the one already on the page is not the one still waiting.
    it('stays waiting although an earlier message reads the same', async () => {
        const earlier = asked('r0', 'yes', '2026-10-23T09:00:00Z')
        server(true, [earlier, first])
        await open()
        send('yes')
        forget()
        await open()
        expect(waiting()).toEqual(['yes'])
    })

    it('is history once the server has stored it', async () => {
        await sendAndLeave('stored')
        server(true, [first, asked('r2', 'stored', new Date().toISOString())])
        await open()
        expect(waiting()).toEqual([])
    })

    it('is not kept once the conversation is idle', async () => {
        await sendAndLeave('stopped')
        server(false, [first])
        await open()
        expect(waiting()).toEqual([])
    })

    it("stays with its own channel's conversation", async () => {
        await sendAndLeave('mine')
        await open('app__other')
        expect(waiting()).toEqual([])
    })
})

describe('a conversation left while it loads', () => {
    it('is not opened behind the person', async () => {
        server(true, [first])
        const loading = open()
        close()
        await loading
        expect(waiting()).toBeUndefined()
        expect(connect).not.toHaveBeenCalled()
    })

    it('opens on its own channel when it is opened again at once', async () => {
        server(false, [first])
        const loading = open()
        close()
        await Promise.all([loading, open()])
        expect(connect.mock.calls.map((call) => call[3])).toEqual(['app__a'])
    })
})

describe('a message sent from here', () => {
    // The server names a refused message by this time.
    it('is drawn with the time its frame carries', async () => {
        server(false, [first])
        await open()
        let ticks = 0
        const clock = vi.spyOn(Date.prototype, 'toISOString').mockImplementation(() => `tick-${++ticks}`)
        send('hello')
        clock.mockRestore()
        const drawn = useTurns.getState().topics[`oz/${topic}`]!.entries.at(-1)!
        expect(drawn.content.Request?.timestamp).toBe((socket.mock.lastCall![2] as { timestamp: string }).timestamp)
    })
})

describe('a queued message sent now', () => {
    const queued = () => useTurns.getState().topics[`oz/${topic}`]!.queued[0]
    const press = () => useTurns.getState().sendNow('oz', topic, queued().sentAt)

    it('is named by the time it was sent at', async () => {
        server(true, [first])
        await open()
        useTurns.getState().send('oz', topic, 'later', undefined, false, null, true)
        const named = (socket.mock.lastCall![2] as { timestamp: string }).timestamp
        press()
        expect(socket.mock.lastCall![2]).toEqual({ send_now: { request_timestamp: named } })
        expect(queued().sending).toBe(true)
    })

    it('stays queued and says so when the connection is down', async () => {
        server(true, [first])
        await open()
        useTurns.getState().send('oz', topic, 'later', undefined, false, null, true)
        socket.mockReturnValueOnce(false)
        press()
        expect(queued()).toMatchObject({ sending: false, nowFailed: true })
    })
})

describe('a conversation left while the agent is busy', () => {
    const frames = () => connect.mock.lastCall![2].onFrame as (raw: unknown) => void
    const reply = () =>
        frames()({ timestamp: new Date().toISOString(), content: { message: { content: 'done' } } })

    it('stays connected until the reply, then closes', async () => {
        server(true, [first])
        await open()
        const undo = vi.fn()
        close()
        whenClosed('oz', topic, undo)
        expect(disconnect).not.toHaveBeenCalled()
        expect(undo).not.toHaveBeenCalled()
        reply()
        expect(disconnect).toHaveBeenCalledOnce()
        expect(undo).toHaveBeenCalledOnce()
        expect(waiting()).toBeUndefined()
    })

    it('is the same connection on the way back, and stays after the reply', async () => {
        server(true, [first])
        await open()
        close()
        await open()
        reply()
        expect(connect).toHaveBeenCalledOnce()
        expect(disconnect).not.toHaveBeenCalled()
    })

    it('closes at once when nothing is running', async () => {
        server(false, [first])
        await open()
        const undo = vi.fn()
        close()
        whenClosed('oz', topic, undo)
        expect(disconnect).toHaveBeenCalledOnce()
        expect(undo).toHaveBeenCalledOnce()
    })
})

describe('a conversation that lends this computer’s tools', () => {
    const call = (id: string, category: string, lent: boolean) => ({
        client_tool_call: { call_id: id, turn_id: 't', category, tool: 'read', arguments: {}, answer: true, ...(lent ? { lent } : {}) },
    })
    const handlers = () => connect.mock.lastCall![2] as { onFrame(raw: unknown): void; onOpen(reopened: boolean): void }
    const results = () =>
        socket.mock.calls.map(([, , frame]) => (frame as { client_tool_result?: { call_id: string; error?: string } }).client_tool_result).filter(Boolean)
    const settled = () => new Promise((done) => setTimeout(done))

    beforeEach(() => {
        remote.hosted.clear()
        remote.reconnected.mockClear()
        socket.mockClear()
        handled.mockReset()
        handled.mockResolvedValue({ ok: 1 })
    })

    it('stays connected when the person leaves it, until remote mode ends', async () => {
        server(false, [first])
        await open()
        remote.hosted.add(`oz/${topic}`)
        close()
        expect(disconnect).not.toHaveBeenCalled()
        remote.hosted.clear()
        remote.ended('oz', topic)
        expect(disconnect).toHaveBeenCalledWith('oz', topic)
    })

    it('keeps its connection when remote mode ends while it is on screen', async () => {
        server(false, [first])
        await open()
        remote.ended('oz', topic)
        expect(disconnect).not.toHaveBeenCalled()
    })

    it('survives a reconnect while the person is elsewhere, and lends again', async () => {
        server(false, [first])
        await open()
        remote.hosted.add(`oz/${topic}`)
        close()
        handlers().onOpen(true)
        await settled()
        expect(remote.reconnected).toHaveBeenCalledWith('oz', topic)
        expect(disconnect).not.toHaveBeenCalled()
    })

    it('answers a lent call only while hosted, and only for a tool marked for it', async () => {
        server(false, [first])
        await open()
        handlers().onFrame(call('c1', 'browser', true))
        remote.hosted.add(`oz/${topic}`)
        handlers().onFrame(call('c2', 'computer', true))
        await settled()
        expect(handled).not.toHaveBeenCalled()
        expect(results().map((r) => [r!.call_id, r!.error?.split(':')[0]])).toEqual([['c1', 'remote_off'], ['c2', 'remote_off']])
        handlers().onFrame(call('c3', 'browser', true))
        handlers().onFrame(call('c4', 'computer', false))
        await settled()
        expect(handled.mock.calls.map(([, ctx]) => ctx.lent)).toEqual([true, false])
    })

    it('tells a cancelled call to stop, and sends nothing for it', async () => {
        server(false, [first])
        await open()
        let signal: AbortSignal | undefined
        let finish = (_: object) => {}
        handled.mockImplementation((_call, ctx) => {
            signal = ctx.signal
            return new Promise((done) => (finish = done))
        })
        handlers().onFrame(call('c5', 'browser', false))
        expect(signal!.aborted).toBe(false)
        handlers().onFrame({ client_tool_cancelled: { call_id: 'c5' } })
        expect(signal!.aborted).toBe(true)
        finish({ ok: 1 })
        await settled()
        expect(results()).toEqual([])
    })
})

describe('a conversation opened again', () => {
    const shown = () => useTurns.getState().topics[`oz/${topic}`]?.entries.map((e) => e.uid)
    const second = asked('r2', 'second', '2026-10-23T11:00:00Z')

    const visit = async (history: ChatMessage[]) => {
        server(false, history)
        await open()
        close()
    }

    it('is drawn at once, then replaced by what the server holds now', async () => {
        await visit([first])
        server(false, [second])
        const loading = open()
        expect(shown()).toEqual(['r1'])
        expect(useTurns.getState().meta[`oz/${topic}`]?.loaded).toBeFalsy()
        await loading
        expect(shown()).toEqual(['r2'])
    })

    it('stays drawn when the read fails', async () => {
        await visit([first])
        vi.mocked(chat.topicHistory).mockRejectedValueOnce(new Error('offline'))
        await open()
        expect(shown()).toEqual(['r1'])
    })

    it('is not drawn from another channel', async () => {
        await visit([first])
        const loading = open('app__other')
        expect(shown()).toEqual([])
        await loading
    })

    it('is not drawn once deleted, though it closed after that', async () => {
        server(false, [first])
        await open()
        useTurns.getState().forget('oz', topic, 'app__a')
        close()
        const loading = open()
        expect(shown()).toEqual([])
        await loading
    })

    it('is not drawn after a sign-out, even one that closes it late', async () => {
        await visit([first])
        server(false, [first])
        await open()
        const me = signedOut.user!
        signedOut.user = null
        signedOut.notify({ user: null }, { user: me })
        close()
        signedOut.user = me
        const loading = open()
        expect(shown()).toEqual([])
        await loading
    })

    it('is let go once ten others were left after it', async () => {
        await visit([first])
        const oldest = topic
        for (let i = 0; i < 10; i++) {
            topic = `${oldest}-${i}`
            await visit([first])
        }
        topic = oldest
        const loading = open()
        expect(shown()).toEqual([])
        await loading
    })
})

describe('a voice message', () => {
    const recording = { filename: 'a.wav', content: { local: '/files/a.wav' } }
    const reply = (uid: string, text: string) => ({
        timestamp: '2026-10-23T10:00:05Z',
        history_uid: uid,
        content: { message: { content: text } },
        attachments: [],
    })
    const arrives = (frame: object) => connect.mock.calls.at(-1)![2].onFrame(frame)
    const record = (words?: string) => useTurns.getState().sendAudio('oz', topic, recording, null, undefined, words)

    beforeEach(async () => {
        topic = `voice-${++tests}`
        spoken.mockClear()
        socket.mockClear()
        server(false, [])
        await open()
    })

    it('goes with the words this computer heard, or without any', () => {
        record('hello there')
        record()
        const sent = socket.mock.calls.map(([, , frame]) => (frame as { content: { audio_chat: unknown } }).content.audio_chat)
        expect(sent).toEqual([
            [recording, 'hello there'],
            [recording, null],
        ])
    })

    it('has its reply spoken once, here only', () => {
        arrives(reply('r0', 'to somebody else'))
        expect(spoken).not.toHaveBeenCalled()
        record('hello')
        arrives(reply('r1', 'hi'))
        arrives(reply('r2', 'and another thing'))
        expect(spoken.mock.calls).toEqual([['oz', topic, 'r1', 'hi']])
    })
})
