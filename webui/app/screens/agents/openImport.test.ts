import { beforeEach, describe, expect, it, vi } from 'vitest'

const inspectImport = vi.fn()
vi.mock('../../api/endpoints/agentFile', () => ({ inspectImport: (f: File) => inspectImport(f) }))

import { heldImport, dropImport } from '../../lib/importDraft'
import { useSession } from '../../stores/session'
import { useToasts } from '../../stores/toasts'
import { openImport } from './openImport'

const file = new File(['agent: {}'], 'Pele.Vizierfile')
const as = (permissions: string[]) =>
    useSession.setState({ user: { permissions } as unknown as NonNullable<ReturnType<typeof useSession.getState>['user']> })

describe('openImport', () => {
    beforeEach(() => {
        inspectImport.mockReset()
        dropImport()
        useToasts.setState({ items: [] } as never)
    })

    it('opens the import page with the file held', async () => {
        as(['agents:create'])
        inspectImport.mockResolvedValue({ agent: { name: 'Pele' } })
        const navigate = vi.fn()
        await openImport(file, navigate)
        expect(navigate).toHaveBeenCalledWith('/agents/new?import=1')
        expect(heldImport()?.file.name).toBe('Pele.Vizierfile')
    })

    it('tells a person who may not create agents, and opens nothing', async () => {
        as([])
        const navigate = vi.fn()
        await openImport(file, navigate)
        expect(navigate).not.toHaveBeenCalled()
        expect(inspectImport).not.toHaveBeenCalled()
        expect(JSON.stringify(useToasts.getState())).toContain('can’t create agents')
    })

    it('stays where it was for a file that can’t be read', async () => {
        as(['agents:create'])
        inspectImport.mockRejectedValue(new Error('damaged'))
        const navigate = vi.fn()
        await openImport(file, navigate)
        expect(navigate).not.toHaveBeenCalled()
        expect(JSON.stringify(useToasts.getState())).toContain('Nothing was changed')
    })
})
