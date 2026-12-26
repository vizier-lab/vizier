import { expect, it } from 'vitest'
import { useAgentAccess } from '../../stores/agentAccess'
import { browserTools } from '../clientTools/browser'

it('offers the browser to every agent, for as long as it is on', () => {
    const tools = browserTools({})
    const offeredTo = (agent: string) => tools.filter((t) => t.offered?.(agent)).length
    expect(offeredTo('oz')).toBe(0)
    useAgentAccess.setState({ browser: true })
    expect([offeredTo('oz'), offeredTo('ada')]).toEqual([tools.length, tools.length])
    useAgentAccess.setState({ browser: false })
    expect(offeredTo('oz')).toBe(0)
})
