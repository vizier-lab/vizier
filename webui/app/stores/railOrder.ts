// The order of the rail's agents and apps (spec 072 Story 7), kept in this browser as the agents'
// order always was.

import { create } from 'zustand'
import { storedKeys } from '../lib/apps/rail'
import { read, write } from '../lib/remember'

const ORDER_KEY = 'vizier.rail.order'

type RailOrderStore = {
    /** An agent by its id, an app as `app:<id>`. */
    order: string[]
    /** Keep the rail's tiles in this order, given by their `agent:<id>` and `app:<id>` keys. */
    save: (keys: string[]) => void
}

export const useRailOrder = create<RailOrderStore>()((set) => ({
    order: read<string[]>(ORDER_KEY, []),
    save: (keys) => {
        const order = storedKeys(keys)
        set({ order })
        write(ORDER_KEY, order)
    },
}))
