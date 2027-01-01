import { beforeEach, describe, expect, it, vi } from 'vitest'

const openImport = vi.fn()
vi.mock('../agents/openImport', () => ({ openImport: (...a: unknown[]) => openImport(...a) }))
const importKind = vi.fn()
vi.mock('../../lib/importKind', () => ({ importKind: (f: File) => importKind(f) }))

const choose = vi.fn()
vi.mock('../../stores/appImport', () => ({ IMPORT_APP_PATH: '/import-app', useAppImport: { getState: () => ({ choose }) } }))

import { useCapabilities } from '../../stores/capabilities'
import { useToasts } from '../../stores/toasts'
import { openImportFile } from './openImportFile'

const file = new File(['x'], 'a.vz')
const said = () => JSON.stringify(useToasts.getState().items)

describe('openImportFile', () => {
    beforeEach(() => {
        openImport.mockReset()
        importKind.mockReset()
        useToasts.setState({ items: [] })
        useCapabilities.setState({ apps: false })
    })

    it('opens an agent file', async () => {
        importKind.mockResolvedValue('agent')
        const navigate = vi.fn()
        await openImportFile([file], navigate)
        expect(openImport).toHaveBeenCalledWith(file, navigate)
    })

    it('refuses several files without reading any', async () => {
        await openImportFile([file, file], vi.fn())
        expect(said()).toContain('Choose one file')
        expect(importKind).not.toHaveBeenCalled()
    })

    it('opens an app file where apps are', async () => {
        useCapabilities.setState({ apps: true })
        importKind.mockResolvedValue('app')
        const navigate = vi.fn()
        await openImportFile([file], navigate)
        expect(choose).toHaveBeenCalledWith(file)
        expect(navigate).toHaveBeenCalledWith('/import-app')
    })

    it('says what the file is not, and where apps are', async () => {
        importKind.mockResolvedValueOnce('neither').mockResolvedValueOnce('app')
        await openImportFile([file], vi.fn())
        await openImportFile([file], vi.fn())
        expect(said()).toContain('isn’t an agent or app file')
        expect(said()).toContain('Apps are part of the desktop app')
        expect(openImport).not.toHaveBeenCalled()
    })
})
