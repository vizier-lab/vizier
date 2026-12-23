// What the island shows and says, apart from how it is drawn.

import type { ClientCallView, Turn } from '../api/frames'
import type { CompanionAbilities, CompanionPermission, CompanionQuestion, CompanionShared, CompanionStatus } from '../api/transport'
import { COMPUTER_CATEGORY, REQUEST_TOOL, type RequestState } from './clientTools/computer'

export type AskWords = {
    title: string
    body: string
    yes: { label: string; danger?: boolean }
    no: { label: string }
    /** At the end of the first line. */
    waiting: string
}

const quoted = (text: string) => `“${text}”`

/** The step in question, in the person's words. */
function stepTitle({ action, on }: CompanionQuestion): string {
    if (action === 'keys') return `Press ${on.replace(/\+/g, ' + ')}?`
    if (action === 'type') return 'Type this?'
    if (!on.trim()) return action === 'drag' ? 'Drag this?' : 'Press something without a name?'
    switch (action) {
        case 'press':
            return `Press ${quoted(on)}?`
        case 'set_text':
            return `Fill in ${quoted(on)}?`
        case 'select':
            return `Choose ${quoted(on)}?`
        case 'toggle':
            return `Switch ${quoted(on)}?`
        default:
            return `Use ${quoted(on)}?`
    }
}

export function askWords(question: CompanionQuestion, agent: string): AskWords {
    const waiting = 'waiting for you'
    switch (question.kind) {
        case 'control':
            return {
                title: `Let ${agent} click and type?`,
                body: 'Only in what you share, until you end companion mode. It still asks before sending or deleting.',
                yes: { label: 'Allow this session' },
                no: { label: 'Just show me' },
                waiting,
            }
        case 'borrow':
            return {
                title: `Lend ${agent} your mouse and keyboard?`,
                body: `${question.window || 'This window'} ignores clicks made in the background. ${agent} uses yours for a moment at a time and gives them back. Move the mouse or press a key to take over.`,
                yes: { label: 'Lend this session' },
                no: { label: 'I’ll do it myself' },
                waiting,
            }
        case 'step':
            return {
                title: question.text,
                body: `${agent} goes on once it’s done.`,
                yes: { label: 'Done' },
                no: { label: 'Skip this step' },
                waiting: 'needs you',
            }
        default: {
            const why = { sends: 'This may send something', deletes: 'This may delete something', unknown: 'Nothing says what it does' }[question.kind]
            const text = question.action === 'type' && question.on ? question.on : question.text
            return {
                title: stepTitle(question),
                body: [`${why}, in ${question.window || 'the shared window'}.`, text && quoted(text)].filter(Boolean).join(' '),
                yes: { label: 'Go ahead', danger: question.kind === 'deletes' },
                no: { label: 'Don’t' },
                waiting,
            }
        }
    }
}

/** The × and Escape: working agents are left to it, otherwise companion mode is over. */
export const closeMeans = (busy: boolean, question: CompanionQuestion | null | undefined): 'hide' | 'end' => (busy || question ? 'hide' : 'end')

/** A hidden island shows itself again when the agent has finished or needs the person. */
export function comesBack(before: { busy: boolean; question?: number }, now: { busy: boolean; question?: number }): boolean {
    return (before.busy && !now.busy) || (now.question !== undefined && now.question !== before.question)
}

/** The system's permissions to show, or null when nothing the person can give is missing. */
export function missingPermissions(can: CompanionAbilities): { which: CompanionPermission; allowed: boolean }[] | null {
    const needs = (['read', 'pictures'] as const).some((k) => can[k].state === 'needs_permission')
    if (!needs) return null
    return [
        { which: 'accessibility', allowed: can.read.state === 'yes' },
        { which: 'screen_recording', allowed: can.pictures.state === 'yes' },
    ]
}

/** What a call that is running does, when the agent gave its work no words of its own. */
export function callWords(tool: string, args: Record<string, unknown>, shared: CompanionShared[]): string {
    const item = shared.find((s) => s.id === args.item) ?? (shared.length === 1 ? shared[0] : undefined)
    const where = item?.title ?? 'what you share'
    switch (tool) {
        case 'look':
            return `Reading ${where}`
        case 'point':
            return 'Showing you where'
        case 'wait':
            return `Waiting for ${where}`
        case 'ask_step':
            return 'Waiting for you'
        default:
            return `Working in ${where}`
    }
}

/** The agent's request to see a window that nobody has answered, in the newest turn. */
export function openRequest(turns: Turn[]): ClientCallView | undefined {
    const last = turns[turns.length - 1]
    const call = last && [...last.clientCalls].reverse().find((c) => c.category === COMPUTER_CATEGORY.name && c.tool === REQUEST_TOOL)
    return call && !(call.state as RequestState | undefined)?.answer ? call : undefined
}

const list = (names: string[]) => (names.length < 2 ? (names[0] ?? '') : `${names.slice(0, -1).join(', ')} and ${names[names.length - 1]}`)

// The agent reads these as the person's own words.
export const sharedAnswer = (windows: string[]) => `You can see ${list(windows)} now.`
export const DECLINED_ANSWER = 'I won’t share a window. Carry on without it.'

/** Whether the island is on this conversation. */
export const isInIsland = (status: CompanionStatus | null, agentId: string, topicId: string | undefined) =>
    !!status?.open && status.agent_id === agentId && status.topic_id === topicId

/** The keys in the person's words: "Ctrl + Alt + Space". */
export const keysText = (keys: string) => keys.replace(/\+/g, ' + ')

type Pressed = Pick<KeyboardEvent, 'code' | 'ctrlKey' | 'altKey' | 'shiftKey' | 'metaKey'>

const HELD_ONLY = /^(Control|Alt|Shift|Meta|OS)(Left|Right)?$/

/**
 * The shortcut that was pressed, as the shell writes it, or null while only keys that are held
 * down are pressed. By the key's place, since Alt changes the letter on many keyboards.
 */
export function pressedShortcut(e: Pressed): string | null {
    if (!e.code || HELD_ONLY.test(e.code)) return null
    const held = [e.ctrlKey && 'Ctrl', e.altKey && 'Alt', e.shiftKey && 'Shift', e.metaKey && 'Super'].filter(Boolean)
    return [...held, e.code.replace(/^(Key|Digit)/, '')].join('+')
}
