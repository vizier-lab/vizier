import { beforeEach, describe, expect, it, vi } from 'vitest'

const inspectImport = vi.fn()
vi.mock('../../api/endpoints/agentFile', () => ({ inspectImport: (f: File) => inspectImport(f) }))

import { useImport } from '../../lib/importDraft'
import { useSession } from '../../stores/session'
import { useToasts } from '../../stores/toasts'
import { openImport } from './openImport'

const file = new File(['agent: {}'], 'Pele.Vizierfile')
const as = (permissions: string[]) =>
    useSession.setState({ user: { permissions } as unknown as NonNullable<ReturnType<typeof useSession.getState>['user']> })

describe('openImport', () => {
    beforeEach(() => {
        inspectImport.mockReset()
        useImport.getState().drop()
        useToasts.setState({ items: [] } as never)
    })

    it('opens the import page at once, before the file is read', () => {
        as(['agents:create'])
        inspectImport.mockReturnValue(new Promise(() => {}))
        const navigate = vi.fn()
        openImport(file, navigate)
        expect(navigate).toHaveBeenCalledWith('/agents/import')
        expect(useImport.getState().held).toMatchObject({ stage: 'sending', file })
    })

    it('keeps a file already read until the person says to replace it', () => {
        as(['agents:create'])
        useImport.setState({ held: { stage: 'ready', file, plan: {} as never } })
        const next = new File(['agent: {}'], 'Other.Vizierfile')
        const navigate = vi.fn()
        openImport(next, navigate)
        expect(useImport.getState()).toMatchObject({ pending: next, held: { stage: 'ready', file } })
        expect(inspectImport).not.toHaveBeenCalled()
    })

    it('tells a person who may not create agents, and opens nothing', () => {
        as([])
        const navigate = vi.fn()
        openImport(file, navigate)
        expect(navigate).not.toHaveBeenCalled()
        expect(inspectImport).not.toHaveBeenCalled()
        expect(JSON.stringify(useToasts.getState())).toContain('can’t create agents')
    })
})
