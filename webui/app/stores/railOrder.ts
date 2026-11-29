// The order of the rail's two sections, the agents and the apps (spec 072 Story 7), kept in this
// browser as the agents' order always was.

import { create } from 'zustand'
import { read, write } from '../lib/remember'

const ORDER_KEY = 'vizier.rail.order'

type RailOrderStore = {
    /** An agent by its id, an app as `app:<id>`. The agents come first, then the apps. */
    order: string[]
    /** Keep the rail's two sections in this order: the agents by their id, the apps as `app:<id>`. */
    save: (sections: { agents: string[]; apps: string[] }) => void
}

export const useRailOrder = create<RailOrderStore>()((set) => ({
    order: read<string[]>(ORDER_KEY, []),
    save: ({ agents, apps }) => {
        const order = [...agents, ...apps]
        set({ order })
        write(ORDER_KEY, order)
    },
}))
