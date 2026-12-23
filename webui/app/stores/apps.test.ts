import { beforeEach, describe, expect, it, vi } from 'vitest'
import type { AppDetail } from '../api/endpoints/apps'
import * as api from '../api/endpoints/apps'
import { useApps } from './apps'

vi.mock('../api/endpoints/apps', () => ({
    deleteApp: vi.fn(async () => 'removed'),
    getApp: vi.fn(),
    listApps: vi.fn(async () => []),
    createApp: vi.fn(),
    createAppFromPage: vi.fn(),
    setAppVersion: vi.fn(),
    updateApp: vi.fn(),
}))

const habits = { id: 'ap_1', name: 'Habits', draft: false, locked: false } as unknown as AppDetail

const held = () => {
    const { apps, details, missing } = useApps.getState()
    return { listed: apps.map((a) => a.id), detail: !!details.ap_1, missing: !!missing.ap_1 }
}

beforeEach(() => {
    vi.clearAllMocks()
    useApps.setState({ apps: [habits], details: { ap_1: habits }, missing: {} })
})

describe('removing an app', () => {
    it('forgets it once the server has', async () => {
        await useApps.getState().remove('ap_1')
        expect(api.deleteApp).toHaveBeenCalledWith('ap_1')
        expect(held()).toEqual({ listed: [], detail: false, missing: false })
    })

    it('keeps it when the server refuses', async () => {
        vi.mocked(api.deleteApp).mockRejectedValueOnce(new Error('no'))
        await expect(useApps.getState().remove('ap_1')).rejects.toThrow('no')
        expect(held()).toEqual({ listed: ['ap_1'], detail: true, missing: false })
    })

    it('says it is gone to a tab that hears of it', () => {
        useApps.getState().gone('ap_1')
        expect(held()).toEqual({ listed: [], detail: false, missing: true })
    })

    // The desktop can tell the tab doing the removing before the request has answered.
    it('is quiet about its own removal', async () => {
        let answer: (value: string) => void = () => {}
        vi.mocked(api.deleteApp).mockReturnValueOnce(new Promise<string>((resolve) => (answer = resolve)))
        const removing = useApps.getState().remove('ap_1')
        useApps.getState().gone('ap_1')
        expect(held()).toMatchObject({ detail: true, missing: false })
        answer('removed')
        await removing
        expect(held()).toMatchObject({ listed: [], detail: false, missing: false })
    })
})
