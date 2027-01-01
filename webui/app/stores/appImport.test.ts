import { beforeEach, describe, expect, it, vi } from 'vitest'

const inspect = vi.fn()
const discard = vi.fn()
vi.mock('../api/transport', () => ({ transport: { desktop: { appImport: { inspect: (f: File) => inspect(f), discard: (id: string) => discard(id) } } } }))

import { useAppImport } from './appImport'

const file = new File(['x'], 'a.vzapp')

describe('the app file being imported', () => {
    beforeEach(() => {
        useAppImport.getState().drop()
        inspect.mockReset()
        discard.mockReset()
    })

    it('is read, and asks before another takes its place', async () => {
        inspect.mockResolvedValue({ id: 'one', preview: {} })
        await useAppImport.getState().open(file)
        const next = new File(['y'], 'b.vzapp')
        useAppImport.getState().choose(next)
        expect(useAppImport.getState()).toMatchObject({ pending: next, held: { stage: 'ready', id: 'one' } })
        useAppImport.getState().drop()
        expect(discard).toHaveBeenCalledWith('one')
    })

    it('says why it could not be read', async () => {
        inspect.mockRejectedValue(new Error('it isn’t an app file'))
        await useAppImport.getState().open(file)
        expect(useAppImport.getState().held).toMatchObject({ stage: 'failed', reason: 'it isn’t an app file' })
    })

    it('drops what arrives after it was let go of', async () => {
        let finish: (v: unknown) => void = () => {}
        inspect.mockReturnValue(new Promise((resolve) => (finish = resolve)))
        const opening = useAppImport.getState().open(file)
        useAppImport.getState().drop()
        finish({ id: 'late', preview: {} })
        await opening
        expect(useAppImport.getState().held.stage).toBe('none')
        expect(discard).toHaveBeenCalledWith('late')
    })
})
