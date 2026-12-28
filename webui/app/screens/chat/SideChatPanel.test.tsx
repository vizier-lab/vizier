import { renderToString } from 'react-dom/server'
import { describe, expect, it } from 'vitest'
import { SideChatPanel } from './SideChatPanel'

/** The panel as the chat draws it, with one question in flight. */
const draw = () =>
    renderToString(<SideChatPanel agentId="oz" agentName="Archivist" question="What is the parser doing?" />)

describe('the side chat while it waits for an answer', () => {
    it('says what the agent is doing on the live line of the main chat', () => {
        const html = draw()
        expect(html).toContain('>is ')
        expect(html).toContain('text-sweep')
    })

    it('is a status, not just a line of text', () => {
        expect(draw()).toContain('role="status"')
    })
})
