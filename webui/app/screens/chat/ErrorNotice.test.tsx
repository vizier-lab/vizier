import { renderToString } from 'react-dom/server'
import { MemoryRouter } from 'react-router'
import { describe, expect, it, vi } from 'vitest'
import { ErrorNotice } from './ErrorNotice'

vi.mock('../../api/transport', () => ({ isDesktop: false, transport: { authMode: 'http' } }))

const draw = (kind: string) =>
    renderToString(
        <MemoryRouter>
            <ErrorNotice
                kind={kind}
                message="the model “collection.abcd/m-1” is not allowed for this role"
                agentName="Nancy"
                agentId="nancy"
                configHref="/nancy/config"
                providersHref="/settings/providers"
                healthHref="/nancy/details"
            />
        </MemoryRouter>
    )

describe('model_not_allowed', () => {
    it('names the refusal and offers another model', () => {
        const html = draw('model_not_allowed')
        expect(html).toContain('This model is not allowed for you')
        expect(html).toContain('Choose another model')
        expect(html).toContain('is not allowed for this role')
    })
})
