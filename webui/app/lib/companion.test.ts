import { describe, expect, it } from 'vitest'
import type { ChatMessage, ClientCallView, Turn } from '../api/frames'
import type { CompanionAbilities, CompanionQuestion, CompanionStatus } from '../api/transport'
import { askWords, callWords, closeMeans, comesBack, isInIsland, missingPermissions, openRequest, sharedAnswer, shareWords, shortModel, turnWords } from './companion'

const question = (q: Partial<CompanionQuestion>): CompanionQuestion => ({ id: 1, kind: 'sends', action: 'press', on: 'Send', window: 'Mail', text: '', ...q }) as CompanionQuestion

describe('what the island asks', () => {
    it('names the control and the window before something is sent', () => {
        const words = askWords(question({}), 'Linus')
        expect(words.title).toBe('Press “Send”?')
        expect(words.body).toContain('Mail')
        expect(words.yes.danger).toBeFalsy()
    })

    it('marks a deletion as dangerous', () => {
        expect(askWords(question({ kind: 'deletes', on: 'Delete' }), 'Linus').yes.danger).toBe(true)
    })

    it('says so when a control has no name', () => {
        expect(askWords(question({ kind: 'unknown', on: ' ' }), 'Linus').title).toBe('Press something without a name?')
    })

    it('shows the text that is about to be typed', () => {
        expect(askWords(question({ action: 'type', on: 'rm -rf' }), 'Linus').body).toContain('rm -rf')
    })

    it('asks for control and for the mouse as two different things', () => {
        const control = askWords(question({ kind: 'control' }), 'Linus')
        const borrow = askWords(question({ kind: 'borrow', window: 'Paint' }), 'Linus')
        expect(control.title).not.toBe(borrow.title)
        expect(borrow.body).toContain('Paint')
    })
})

describe('putting the island away', () => {
    it('ends companion mode only when nothing is going on', () => {
        expect(closeMeans(false, null)).toBe('end')
        expect(closeMeans(true, null)).toBe('hide')
        expect(closeMeans(false, question({}))).toBe('hide')
    })

    it('comes back when the agent is done or asks', () => {
        expect(comesBack({ busy: true }, { busy: false })).toBe(true)
        expect(comesBack({ busy: true }, { busy: true, question: 2 })).toBe(true)
        expect(comesBack({ busy: true, question: 2 }, { busy: true, question: 2 })).toBe(false)
        expect(comesBack({ busy: false }, { busy: false })).toBe(false)
    })
})

describe('what is missing from the system', () => {
    const yes = { state: 'yes' } as const
    const all = { read: yes, pictures: yes, act: yes, borrow: yes, place: yes, previews: true } as unknown as CompanionAbilities

    it('is nothing when it can do everything', () => expect(missingPermissions(all)).toBeNull())

    it('is each permission not given yet', () => {
        const pictures = { state: 'needs_permission', which: 'screen_recording', reason: '' }
        expect(missingPermissions({ ...all, pictures } as CompanionAbilities)).toEqual([
            { which: 'accessibility', allowed: true },
            { which: 'screen_recording', allowed: false },
        ])
    })
})

describe('a request to see a window', () => {
    const call = (state?: unknown) => ({ callId: 'c1', category: 'computer', tool: 'request', args: {}, state }) as unknown as ClientCallView
    const turn = (...calls: ClientCallView[]) => ({ clientCalls: calls }) as Turn

    it('is open until it is answered', () => {
        expect(openRequest([turn(call())])?.callId).toBe('c1')
        expect(openRequest([turn(call({ answer: 'declined' }))])).toBeUndefined()
    })

    it('is over once the conversation has moved on', () => {
        expect(openRequest([turn(call()), turn()])).toBeUndefined()
        expect(openRequest([])).toBeUndefined()
    })

    it('is answered with the names of what is shared', () => {
        expect(sharedAnswer(['Budget', 'Mail', 'Notes'])).toBe('You can see Budget, Mail and Notes now.')
    })
})

describe('which conversation the island has', () => {
    it('is only the one it is open on', () => {
        const open = { open: true, agent_id: 'a', topic_id: 't' } as CompanionStatus
        expect(isInIsland(open, 'a', 't')).toBe(true)
        expect(isInIsland(open, 'a', 'u')).toBe(false)
        expect(isInIsland(open, 'a', undefined)).toBe(false)
        expect(isInIsland({ open: false } as CompanionStatus, 'a', 't')).toBe(false)
        expect(isInIsland(null, 'a', 't')).toBe(false)
    })
})

describe('the words of a running call', () => {
    const shared = [
        { id: 'w1', kind: 'window' as const, title: 'Budget', app: 'Excel', visible: true },
        { id: 'w2', kind: 'window' as const, title: 'Mail', app: 'Mail', visible: true },
    ]
    it('names the window it is about', () => expect(callWords('look', { item: 'w2' }, shared)).toBe('Reading Mail'))
    it('names none when it is not known', () => expect(callWords('look', {}, shared)).toBe('Reading what you share'))
})

describe('the button that shares', () => {
    it('says what will be shared', () => {
        expect(shareWords([])).toBe('Choose what to share')
        expect(shareWords(['Budget.xlsx'])).toBe('Share Budget.xlsx')
        expect(shareWords(['Budget.xlsx', 'Mail'])).toBe('Share 2 windows')
        expect(shareWords([null])).toBe('Share entire screen')
    })
})

describe('the model beside Send', () => {
    it('leaves out who provides it', () => {
        expect(shortModel('claude-sonnet-5.6')).toBe('claude-sonnet-5.6')
        expect(shortModel('deepseek/deepseek-flash')).toBe('deepseek-flash')
    })
})

describe('a turn in the island', () => {
    const said = (uid: string, chat: string) => ({ uid, content: { Request: { content: { chat } } } }) as unknown as ChatMessage
    const steer = (uid: string, chat: string) => ({ kind: 'steer', id: uid, entry: said(uid, chat) }) as Turn['blocks'][number]
    const message = (text: string) => ({ kind: 'message', id: text, text }) as Turn['blocks'][number]
    const turn = (blocks: Turn['blocks']): Turn => ({ key: 'a', request: said('a', 'Freeze the header'), blocks, live: true, clientCalls: [], questions: [], pages: [] })

    it('shows steering with the message it adds to', () => {
        expect(turnWords(turn([steer('b', 'And make it bold')])).asked.map((a) => a.text)).toEqual(['Freeze the header', 'And make it bold'])
    })

    it('shows the words of steering that was spoken', () => {
        const recording = { filename: 'u-1.wav', content: { local: '/files/u-1' } }
        const entry = { uid: 'b', content: { Request: { content: { audio_chat: [recording, 'And make it bold'] } } } } as unknown as ChatMessage
        const spoken = { kind: 'steer', id: 'b', entry } as Turn['blocks'][number]
        expect(turnWords(turn([spoken])).asked.map((a) => a.text)).toEqual(['Freeze the header', 'And make it bold'])
    })

    it('leaves out what the agent said before it was steered', () => {
        const before = [message('Looking at the sheet'), steer('b', 'And make it bold')]
        expect(turnWords(turn(before)).answer).toBeNull()
        expect(turnWords(turn([...before, message('Making it bold')])).answer).toBe('Making it bold')
    })
})
