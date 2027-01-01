import { renderToString } from 'react-dom/server'
import { MemoryRouter } from 'react-router'
import { describe, expect, it, vi } from 'vitest'
import type { ChatMessage, VizierAttachment } from '../../api/frames'
import { emptyTopic } from '../../lib/frames'
import { MessageList } from './MessageList'

vi.mock('../../api/transport', () => ({ isDesktop: false, transport: { authMode: 'http' } }))

const session = { agent_id: 'oz', channel: 'vizier-webui', topic: 't' }

const entry = (uid: string, content: ChatMessage['content'], timestamp = '2026-10-23T10:00:00Z'): ChatMessage => ({
    uid,
    timestamp,
    vizier_session: session,
    content,
})

const draw = (entries: ChatMessage[]) => {
    const state = { ...emptyTopic(session), entries }
    return renderToString(
        <MessageList
            state={state}
            agent={{ id: 'oz', name: 'Oz' }}
            hasOlder={false}
            loadingOlder={false}
            onLoadOlder={() => {}}
            onReact={() => {}}
        />
    )
}

describe('a message waiting for the agent', () => {
    const waiting = (text: string, sending?: boolean) =>
        renderToString(
            <MessageList
                state={{ ...emptyTopic(session), phase: 'working', queued: [{ id: '1', text, sending, sentAt: 't1' }] }}
                agent={{ id: 'oz', name: 'Oz' }}
                hasOlder={false}
                loadingOlder={false}
                onLoadOlder={() => {}}
                onReact={() => {}}
                onSendNow={() => {}}
            />
        )

    it('can be sent now', () => {
        expect(waiting('later')).toContain('Send now')
    })

    it('says it is sending once pressed', () => {
        expect(waiting('soon', true)).toContain('Sending…')
        expect(waiting('soon', true)).not.toContain('Send now')
    })

    it('has nothing to press when it is a skill', () => {
        expect(waiting('/release-notes v2')).not.toContain('Send now')
    })
})

describe('work the agent was started on', () => {
    it('is a closed divider, with the instruction kept out of the way', () => {
        const html = draw([entry('w', { Request: { user: 'plug', timestamp: '2026-10-23T10:00:00Z', content: { woken: 'a very long instruction' } } })])
        expect(html).toContain('Worked on this')
        expect(html).toContain('aria-expanded="false"')
        expect(html).not.toContain('a very long instruction')
    })
})

describe('the divider a reset leaves behind', () => {
    it('draws a checkpoint and says whether it handed anything over', () => {
        expect(draw([entry('cp', { Checkpoint: 'the handover' })])).toContain('Checkpoint · handed over')
    })

    it('says a checkpoint with no handover left nothing to open', () => {
        const html = draw([entry('cp', { Checkpoint: { handover: null, timestamp: '2026-10-23T10:00:00Z' } })])
        expect(html).toContain('Checkpoint · no handover')
        expect(html).not.toContain('handed over')
    })
})

describe('a command the person ran', () => {
    it('is written out, so /lobotomy is not just a bare divider', () => {
        const html = draw([
            entry('cmd', { Command: 'lobotomy' }),
            entry('cp', { Checkpoint: { handover: null, timestamp: '2026-10-23T10:00:01Z' } }, '2026-10-23T10:00:01Z'),
        ])
        expect(html).toContain('lobotomy')
        expect(html).toContain('text-live-text')
    })

    it('is written out for /checkpoint too', () => {
        const html = draw([
            entry('cmd', { Command: 'checkpoint' }),
            entry('cp', { Checkpoint: 'the handover' }, '2026-10-23T10:00:01Z'),
        ])
        expect(html).toContain('text-live-text')
    })

    it('draws a skill as the message typed, with the /word highlighted and no chip', () => {
        const html = draw([
            entry('req', {
                Request: { timestamp: '2026-10-23T10:00:00Z', user: 'me', content: { chat: '/code-review the queue' }, metadata: { invoked_skill: 'code-review' } },
            } as ChatMessage['content']),
        ])
        expect(html).toContain('<span class="text-live-text">/code-review</span>')
        expect(html).toContain(' the queue')
    })

    it('does not repeat /abort: the line says the agent stopped', () => {
        const html = draw([
            entry('req', { Request: { timestamp: '2026-10-23T10:00:00Z', user: 'me', content: { chat: 'hi' } } }),
            entry('cmd', { Command: 'abort' }, '2026-10-23T10:00:01Z'),
        ])
        expect(html).not.toContain('text-live-text')
        expect(html).toContain('>stopped<')
    })

    it('leaves the stop to the trail, which says it stopped', () => {
        const html = draw([
            entry('req', { Request: { timestamp: '2026-10-23T10:00:00Z', user: 'me', content: { chat: 'hi' } } }),
            entry('c1', { ToolCall: { call_id: 'c1', name: 'memory_search', arguments: { query: 'x' } } }, '2026-10-23T10:00:01Z'),
            entry('cmd', { Command: 'abort' }, '2026-10-23T10:00:02Z'),
        ])
        expect(html.match(/>stopped</g)).toHaveLength(1)
        // Stopping is a choice, not a failure.
        expect(html).not.toContain('text-failed-text')
    })
})

describe('a turn that carried on after a restart', () => {
    const turn = (resumed?: boolean) =>
        draw([
            entry('req', { Request: { timestamp: '2026-10-23T10:00:00Z', user: 'me', content: { chat: 'hi' } } }),
            entry('res', { Response: { timestamp: '2026-10-23T10:00:05Z', content: { message: { content: 'hello' } }, resumed } } as ChatMessage['content'], '2026-10-23T10:00:05Z'),
        ])

    it('says so beside its time, before the reply', () => {
        const html = turn(true)
        expect(html).toContain('resumed after a restart')
        expect(html.indexOf('resumed after a restart')).toBeLessThan(html.indexOf('hello'))
    })

    it('says nothing otherwise', () => {
        expect(turn()).not.toContain('resumed')
    })
})

describe('a turn that spoke while it worked', () => {
    const report = JSON.stringify({ ok: true, result: 1, stdout: '', tool_calls: [], duration_ms: 3 })
    const turn: ChatMessage[] = [
        entry('req', { Request: { timestamp: '2026-10-23T10:00:00Z', user: 'me', content: { chat: 'hi' } } }),
        entry('c1', { ToolCall: { call_id: 'c1', name: 'execute_python', arguments: { intent: 'first', code: '1' } } }, '2026-10-23T10:00:01Z'),
        entry('r1', { ToolResult: { call_id: 'c1', content: report } }, '2026-10-23T10:00:04Z'),
        entry('say', { AssistantMessage: 'The log points at the deploy.' }, '2026-10-23T10:00:05Z'),
        entry('c2', { ToolCall: { call_id: 'c2', name: 'execute_python', arguments: { intent: 'second', code: '2' } } }, '2026-10-23T10:00:06Z'),
        entry('r2', { ToolResult: { call_id: 'c2', content: report } }, '2026-10-23T10:00:08Z'),
    ]
    const finished = [
        ...turn,
        entry('end', { Response: { timestamp: '2026-10-23T10:00:09Z', content: { message: { content: 'All done.', stats: { duration: { secs: 9, nanos: 0 }, total_input_tokens: 1, total_output_tokens: 1 } as never } } } }, '2026-10-23T10:00:09Z'),
    ]

    // What it said on the way is a message of its own, under the agent's name, splitting the work.
    it('draws a trail, the message, a trail, then the reply', () => {
        const html = draw(finished)
        const worked = [...html.matchAll(/>worked</g)].map((m) => m.index!)
        expect(worked).toHaveLength(2)
        const said = html.indexOf('The log points at the deploy.')
        expect(said).toBeGreaterThan(worked[0])
        expect(worked[1]).toBeGreaterThan(said)
        expect(html.indexOf('All done.')).toBeGreaterThan(worked[1])
    })

    it('lets a message said on the way be copied', () => {
        const html = draw(finished)
        expect(html.match(/aria-label="Copy message"/g) ?? []).toHaveLength(1)
    })

    it('names the agent once, at the top of the turn', () => {
        const html = draw(finished)
        const heads = [...html.matchAll(/type-body-strong text-fg">Oz</g)].map((m) => m.index!)
        expect(heads).toHaveLength(1)
        expect(heads[0]).toBeLessThan(html.indexOf('>worked<'))
    })

    it('keeps stats on the final message, with the whole time there', () => {
        const html = draw(finished)
        expect(html).toContain('9')
        expect(html.indexOf('in ·')).toBeGreaterThan(html.indexOf('All done.'))
    })

    it('shows what it said before the open trail of a turn still running', () => {
        const state = { ...emptyTopic(session), entries: turn, phase: 'running' as never }
        const html = renderToString(
            <MessageList state={state} agent={{ id: 'oz', name: 'Oz' }} hasOlder={false} loadingOlder={false} onLoadOlder={() => {}} onReact={() => {}} />
        )
        // The running head names the newest script's intent, not an idle word.
        expect(html).not.toContain('Oz is ')
        const head = html.indexOf('>second<')
        expect(head).toBeGreaterThan(-1)
        expect(html.indexOf('The log points at the deploy.')).toBeLessThan(head)
    })
})

describe('a message the turn read while it worked (spec 062)', () => {
    const report = JSON.stringify({ ok: true, result: 1, stdout: '', tool_calls: [], duration_ms: 3 })
    const finished: ChatMessage[] = [
        entry('req', { Request: { timestamp: '2026-10-23T10:00:00Z', user: 'me', content: { chat: 'refactor the auth module' } } }),
        entry('c1', { ToolCall: { call_id: 'c1', name: 'execute_python', arguments: { intent: 'first', code: '1' } } }, '2026-10-23T10:00:01Z'),
        entry('r1', { ToolResult: { call_id: 'c1', content: report } }, '2026-10-23T10:00:04Z'),
        // Sent at :02, read at :04: the row's time is where it was read, its request keeps when it was sent.
        entry('steer', { Request: { timestamp: '2026-10-23T10:00:02Z', user: 'me', content: { chat: 'keep the old token format' }, mid_turn: true } }, '2026-10-23T10:00:04Z'),
        entry('c2', { ToolCall: { call_id: 'c2', name: 'execute_python', arguments: { intent: 'second', code: '2' } } }, '2026-10-23T10:00:05Z'),
        entry('r2', { ToolResult: { call_id: 'c2', content: report } }, '2026-10-23T10:00:08Z'),
        entry('end', { Response: { timestamp: '2026-10-23T10:00:09Z', content: { message: { content: 'All done.' } } } }, '2026-10-23T10:00:09Z'),
    ]

    it('draws trail, the message, trail, then the one reply', () => {
        const html = draw(finished)
        const worked = [...html.matchAll(/>worked</g)].map((m) => m.index)
        expect(worked).toHaveLength(2)
        const message = html.indexOf('keep the old token format')
        expect(message).toBeGreaterThan(worked[0]!)
        expect(worked[1]!).toBeGreaterThan(message)
        expect(html.indexOf('All done.')).toBeGreaterThan(worked[1]!)
        expect(html.match(/All done\./g) ?? []).toHaveLength(1)
    })

    it('starts the part after the message with the agent, as the turn starts', () => {
        const html = draw(finished)
        const heads = [...html.matchAll(/type-body-strong text-fg">Oz</g)].map((m) => m.index!)
        expect(heads).toHaveLength(2)
        const message = html.indexOf('keep the old token format')
        expect(heads[0]).toBeLessThan(message)
        expect(heads[1]).toBeGreaterThan(message)
        expect(heads[1]).toBeLessThan(html.lastIndexOf('>worked<'))
        // The second head says when the agent read the message (10:00:04), the row's own time.
        const second = html.slice(heads[1], html.lastIndexOf('>worked<'))
        expect(second).toMatch(/type-mono-xs text-faint">\d{2}:\d{2}</)
    })

    it('draws the message once, inside the turn, after the request that started it', () => {
        // The prompt ruler names the current prompt in its accessible value; that is not drawn.
        const html = draw(finished).replace(/aria-valuetext="[^"]*"/g, '')
        expect(html.match(/keep the old token format/g) ?? []).toHaveLength(1)
        expect(html.indexOf('keep the old token format')).toBeGreaterThan(html.indexOf('refactor the auth module'))
    })
})

describe('an entity wiki link in the conversation (spec 066)', () => {
    const reply =
        'Cites [[artifact:report]], [[function:fetch_weather]], [[skill:summarize|the skill]], [[task:weekly-report]], `[[task:y]]` and [[flavour:vanilla]].'
    const entries: ChatMessage[] = [
        entry('req', { Request: { timestamp: '2026-10-23T10:00:00Z', user: 'me', content: { chat: 'cite your work' } } }),
        entry('end', { Response: { timestamp: '2026-10-23T10:00:05Z', content: { message: { content: reply } } } }, '2026-10-23T10:00:05Z'),
    ]
    const drawRouted = (msgs: ChatMessage[]) =>
        renderToString(
            <MemoryRouter>
                <MessageList
                    state={{ ...emptyTopic(session), entries: msgs }}
                    agent={{ id: 'oz', name: 'Oz' }}
                    hasOlder={false}
                    loadingOlder={false}
                    onLoadOlder={() => {}}
                    onReact={() => {}}
                />
            </MemoryRouter>
        )

    it('rewrites every kind into an internal link, honoring the alias', () => {
        const html = drawRouted(entries)
        expect(html).toContain('href="/oz/artifacts?artifact=report"')
        expect(html).toContain('href="/oz/functions/fetch_weather"')
        expect(html).toContain('href="/oz/skills/summarize"')
        expect(html).toContain('href="/oz/tasks/weekly-report"')
        expect(html).toContain('the skill')
    })

    it('leaves inline code and unknown kinds as literal text', () => {
        const html = drawRouted(entries)
        expect(html).toContain('[[task:y]]')
        expect(html).toContain('[[flavour:vanilla]]')
    })
})

describe('a narrow chat beside a page', () => {
    const asked = [entry('req', { Request: { timestamp: '2026-10-23T10:00:00Z', user: 'me', content: { chat: 'hi' } } })]
    const drawAt = (compact: boolean) =>
        renderToString(
            <MessageList
                state={{ ...emptyTopic(session), entries: asked }}
                agent={{ id: 'oz', name: 'Oz' }}
                hasOlder={false}
                loadingOlder={false}
                onLoadOlder={() => {}}
                onReact={() => {}}
                compact={compact}
            />
        )

    it('keeps room for the prompt ruler in a wide chat', () => {
        const html = drawAt(false)
        expect(html).toContain('md:[--list-pad:56px]')
        expect(html).toContain('aria-valuetext')
    })

    it('puts the prompt ruler at the right of the chat, for the whole of it', () => {
        const html = drawAt(false)
        const ruler = html.slice(html.indexOf('role="slider"'))
        expect(ruler).toContain('aria-label="Prompts"')
        expect(ruler).toContain('aria-valuetext="1 of 1: hi"')
        expect(html).toMatch(/absolute left-0 hidden md:block" style="[^"]*right:0/)
    })

    it('tightens its sides and leaves the ruler out', () => {
        const html = drawAt(true)
        expect(html).toContain('md:[--list-pad:16px]')
        expect(html).not.toContain('md:[--list-pad:56px]')
        expect(html).not.toContain('aria-valuetext')
    })
})

describe('a turn that ends on a question card', () => {
    const asked: ChatMessage[] = [
        entry('req', { Request: { timestamp: '2026-10-23T10:00:00Z', user: 'me', content: { chat: 'get me ready' } } }),
        entry('end', { Response: { timestamp: '2026-10-23T10:00:05Z', content: { message: { content: '', stats: { duration: { secs: 5, nanos: 0 }, total_input_tokens: 1, total_output_tokens: 1 } as never } } } }, '2026-10-23T10:00:05Z'),
    ]

    // The card is what the agent said; the reactions and the model line close the turn under it.
    it('draws the card above the reply footer', () => {
        const html = renderToString(
            <MessageList
                state={{ ...emptyTopic(session), entries: asked }}
                agent={{ id: 'oz', name: 'Oz' }}
                hasOlder={false}
                loadingOlder={false}
                onLoadOlder={() => {}}
                onReact={() => {}}
                questions={() => <div>the question card</div>}
            />
        )
        expect(html).toContain('the question card')
        expect(html.indexOf('in ·')).toBeGreaterThan(html.indexOf('the question card'))
    })
})

describe('a reply that carries an audio file', () => {
    const audio: VizierAttachment = { filename: 'voice_note.mp3', content: { url: 'https://cdn.example/note.mp3' } }

    // The bug: the reply's prose was shown as the transcription of the audio beside it.
    it('does not read a written reply back as the audio\'s transcript', () => {
        const html = draw([
            entry('req', { Request: { timestamp: '2026-10-23T10:00:00Z', user: 'me', content: { chat: 'make a note' } } }),
            entry(
                'end',
                {
                    Response: {
                        timestamp: '2026-10-23T10:00:05Z',
                        content: { message: { content: 'Here is the note.' } },
                        attachments: [audio],
                    },
                },
                '2026-10-23T10:00:05Z'
            ),
        ])
        expect(html).toContain('Here is the note.')
        expect(html).not.toContain('Hide transcript')
        expect(html).not.toContain('Show transcript')
    })

    // A spoken reply's own words are its transcript, and they open in the player.
    it('opens the transcript of a reply the agent spoke', () => {
        const html = draw([
            entry('req', { Request: { timestamp: '2026-10-23T10:00:00Z', user: 'me', content: { chat: 'say it out' } } }),
            entry(
                'end',
                { Response: { timestamp: '2026-10-23T10:00:05Z', content: { audio_reply: [audio, 'Here is the note.', null] } } },
                '2026-10-23T10:00:05Z'
            ),
        ])
        expect(html).toContain('Hide transcript')
        expect(html).toContain('Here is the note.')
    })
})

describe("the agent's picture", () => {
    it('heads its turns and the greeting in place of the sigil', () => {
        const props = { agent: { id: 'oz', name: 'Oz', image: '/pic.png' }, hasOlder: false, loadingOlder: false, onLoadOlder: () => {}, onReact: () => {} }
        const empty = renderToString(<MemoryRouter><MessageList {...props} state={emptyTopic(session)} /></MemoryRouter>)
        expect(empty).toContain('/pic.png')
        const reply = entry('end', { Response: { timestamp: '2026-10-23T10:00:01Z', content: { message: { content: 'Hello.', stats: { duration: { secs: 1, nanos: 0 }, total_input_tokens: 1, total_output_tokens: 1 } as never } } } }, '2026-10-23T10:00:01Z')
        const turn = renderToString(<MessageList {...props} state={{ ...emptyTopic(session), entries: [entry('req', { Request: { timestamp: '2026-10-23T10:00:00Z', user: 'me', content: { chat: 'hi' } } }), reply] }} />)
        expect(turn).toContain('/pic.png')
    })
})

describe('a conversation whose history is not here yet', () => {
    const props = { agent: { id: 'oz', name: 'Oz' }, hasOlder: false, loadingOlder: false, onLoadOlder: () => {}, onReact: () => {} }
    const html = (loading: boolean) => renderToString(<MemoryRouter><MessageList {...props} loading={loading} state={emptyTopic(session)} /></MemoryRouter>)

    it('does not say nothing was sent', () => {
        expect(html(true)).not.toContain('Nothing sent yet')
        expect(html(false)).toContain('Nothing sent yet')
    })
})

describe('an agent that reacts', () => {
    const at = '2026-10-23T10:00:00Z'
    const asked = (reactions: ChatMessage['reactions']): ChatMessage => ({
        ...entry('q', { Request: { user: 'u', timestamp: at, content: { chat: 'thanks' } } }),
        reactions,
    })
    const call = entry('c', { ToolCall: { call_id: '1', name: 'react_to_message', arguments: { emoji: '👍' } } })
    const answer = (content: string) => entry('a', { Response: { timestamp: at, content: { message: { content } } } })
    const agents = [{ user_id: 'oz', user_name: 'Oz the Great', emoji: '👍', kind: 'agent' as const }]

    it('marks the message, naming who reacted, with nothing to press', () => {
        const html = draw([asked(agents), call, answer('See you then.')])
        expect(html).toContain('aria-label="👍 from Oz the Great"')
        expect(html).toContain('See you then.')
        expect(html.match(/<button[^>]*>[^<]*👍/)).toBeNull()
    })

    it('draws no reply and no name line when that was the whole answer', () => {
        const html = draw([asked(agents), call, answer('')])
        expect(html).toContain('👍 from Oz the Great')
        expect(html).not.toContain('data-said')
        expect(html).not.toContain('>Oz<')
    })

    it('still draws an empty reply it did not choose', () => {
        expect(draw([asked([]), answer('')])).toContain('data-said')
    })

    it('shows no mark for a person', () => {
        expect(draw([asked([{ user_id: 'u', emoji: '🎉' }])])).not.toContain('🎉')
    })
})
