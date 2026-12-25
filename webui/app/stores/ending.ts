// Asking before the app does something that ends remote mode: another device may be in use, and the
// person can't see from here that it is.

import { create } from 'zustand'
import { plural } from '../lib/artifacts'
import { toolWords } from '../lib/remoteWords'
import { useRemote } from './remote'

export type Ending =
    | { kind: 'quit' | 'sign_out' | 'restart' | 'update' | 'workspace' | 'add_account' }
    | { kind: 'switch'; to: string }

export type EndingWords = { title: string; message: string; confirm: string }

type EndingStore = {
    asking: EndingWords | null
    answer: (yes: boolean) => void
}

const nothing = () => {}

export const useEnding = create<EndingStore>()(() => ({ asking: null, answer: nothing }))

/** "Remote mode is on for 2 chats.", or nothing while it is off. */
export function remoteInUse(): string {
    const chats = Object.keys(useRemote.getState().hosted).length
    return chats ? `Remote mode is on for ${plural(chats, 'chat')}.` : ''
}

export function endingWords(ending: Ending): EndingWords {
    const inUse = remoteInUse()
    switch (ending.kind) {
        case 'quit': {
            const lends = [...new Set(Object.values(useRemote.getState().hosted).flatMap((h) => h.lends))]
            return {
                title: 'Quit Vizier?',
                message: `${inUse} Your other devices will no longer be able to use the ${toolWords(lends)} on this computer.`,
                confirm: 'Quit',
            }
        }
        case 'switch':
            return { title: `Switch to ${ending.to}?`, message: `${inUse} Switching account turns it off.`, confirm: 'Switch' }
        case 'add_account':
            return { title: 'Switch to the new account?', message: `${inUse} Switching account turns it off.`, confirm: 'Switch' }
        case 'sign_out':
            return { title: 'Sign out?', message: `${inUse} Signing out turns it off.`, confirm: 'Sign out' }
        case 'restart':
            return { title: 'Restart Vizier?', message: `${inUse} Restarting turns it off.`, confirm: 'Restart' }
        case 'update':
            return { title: 'Install the update?', message: `${inUse} Vizier restarts to install, which turns it off.`, confirm: 'Install and restart' }
        case 'workspace':
            return { title: 'Open another workspace?', message: `${inUse} Opening another workspace turns it off.`, confirm: 'Open' }
    }
}

/** Resolves true at once while no conversation uses this computer. */
export function confirmEnding(ending: Ending): Promise<boolean> {
    if (!remoteInUse()) return Promise.resolve(true)
    // Only one question at a time: the newer one stands.
    useEnding.getState().answer(false)
    return new Promise((resolve) =>
        useEnding.setState({
            asking: endingWords(ending),
            answer: (yes) => {
                useEnding.setState({ asking: null, answer: nothing })
                resolve(yes)
            },
        })
    )
}

/** Asks, then turns remote mode off everywhere. False: the person thought better of it. */
export async function endRemote(ending: Ending): Promise<boolean> {
    if (!(await confirmEnding(ending))) return false
    await useRemote.getState().turnOffAll()
    return true
}
