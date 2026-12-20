import { useEffect, useState } from 'react'
import { usageReport } from '../../api/endpoints/usage'
import { cost } from '../../lib/format'

const REFRESH_MS = 5 * 60_000

/**
 * What the agent has spent since midnight, for the end of the Usage row: "~$0.03 today".
 * Nothing when it made no calls, its cost is unknown, or the report can't be read.
 */
export function useTodaySpend(agentId: string): string | undefined {
    const [spend, setSpend] = useState<string>()
    useEffect(() => {
        let alive = true
        setSpend(undefined)
        const load = () => {
            const start = new Date()
            start.setHours(0, 0, 0, 0)
            usageReport(agentId, start, new Date()).then(
                (r) => {
                    if (!alive) return
                    const usd = r.summary.cost_usd
                    setSpend(r.summary.calls > 0 && usd != null ? `${cost(usd)} today` : undefined)
                },
                () => alive && setSpend(undefined)
            )
        }
        load()
        const timer = setInterval(load, REFRESH_MS)
        return () => {
            alive = false
            clearInterval(timer)
        }
    }, [agentId])
    return spend
}
