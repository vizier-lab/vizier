import { useCallback, useEffect, useRef } from 'react'
import { create } from 'zustand'
import type { ActionId } from '../lib/shortcuts/actions'

/** An action as it can be done right now, by the screen that offers it. */
export type Offer = {
    /** Its name here, where that says more: "New chat with Pele". */
    title?: string
    /** Beside the name among search's commands. */
    detail?: string
    run: () => void
}

type Entry = Offer & { owner: symbol }

type ActionsStore = { offers: Partial<Record<ActionId, Entry[]>> }

const useOffers = create<ActionsStore>()(() => ({ offers: {} }))

const change = (id: ActionId, with_: (list: Entry[]) => Entry[]) => useOffers.setState((s) => ({ offers: { ...s.offers, [id]: with_(s.offers[id] ?? []) } }))

/** What can be done now, by action. Where two screens offer the same one, the later screen does it. */
const nowOf = (offers: ActionsStore['offers'], id: ActionId): Offer | undefined => offers[id]?.[offers[id].length - 1]

export const offerOf = (id: ActionId): Offer | undefined => nowOf(useOffers.getState().offers, id)

/** Every action's offer, following what is on screen. */
export function useActions(): (id: ActionId) => Offer | undefined {
    const offers = useOffers((s) => s.offers)
    return useCallback((id: ActionId) => nowOf(offers, id), [offers])
}

/** Offers an action while this component is on screen; pass nothing while it can't be done. */
export function useAction(id: ActionId, offer: Offer | false | null | undefined | '') {
    const latest = useRef(offer)
    useEffect(() => {
        latest.current = offer
    })
    const owner = useRef<symbol>(undefined)
    owner.current ??= Symbol(id)
    const me = owner.current
    const offered = !!offer
    const { title, detail } = offer || {}

    useEffect(() => {
        if (!offered) return
        const run = () => {
            if (latest.current) latest.current.run()
        }
        change(id, (list) => [...list, { owner: me, run }])
        return () => change(id, (list) => list.filter((e) => e.owner !== me))
    }, [id, offered, me])
    // In place, so a new name doesn't move it in front of a later screen's.
    useEffect(() => {
        if (offered) change(id, (list) => list.map((e) => (e.owner === me ? { ...e, title, detail } : e)))
    }, [id, offered, me, title, detail])
}
