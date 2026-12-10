// The person's input on the card's page, sent one at a time so a press and its release reach the
// page in order. Pointer moves and wheel turns that pile up while one is on its way are merged:
// only where the pointer is now matters, and the scroll adds up.

import type { BrowserInput } from '../../api/transport'

type Merge = (queued: BrowserInput, next: BrowserInput) => BrowserInput | undefined

const isMove = (input: BrowserInput) => input.kind === 'mouse' && input.type === 'move'

export const merge: Merge = (queued, next) => {
    if (isMove(queued) && isMove(next)) return next
    if (queued.kind === 'wheel' && next.kind === 'wheel' && queued.modifiers === next.modifiers)
        return { ...next, dx: Number(queued.dx) + Number(next.dx), dy: Number(queued.dy) + Number(next.dy) }
    return undefined
}

/** A function that queues an input and sends the queue in order through `send`. */
export function inputSender(send: (input: BrowserInput) => Promise<void>) {
    const queue: BrowserInput[] = []
    let sending = false
    const pump = async () => {
        if (sending) return
        sending = true
        while (queue.length > 0) {
            const next = queue.shift()!
            // A refused input (the browser was handed back meanwhile) does not hold up the rest.
            await send(next).catch(() => {})
        }
        sending = false
    }
    return (input: BrowserInput) => {
        const last = queue[queue.length - 1]
        const merged = last && merge(last, input)
        if (merged) queue[queue.length - 1] = merged
        else queue.push(input)
        void pump()
    }
}
