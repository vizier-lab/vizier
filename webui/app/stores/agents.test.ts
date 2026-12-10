import { beforeEach, describe, expect, it, vi } from 'vitest'
import type { SetupState } from '../api/endpoints/agents'

const { updateProfile, toastError } = vi.hoisted(() => ({ updateProfile: vi.fn(), toastError: vi.fn() }))
vi.mock('../api/endpoints/agents', async (original) => ({ ...(await original<typeof import('../api/endpoints/agents')>()), updateProfile }))
vi.mock('./toasts', () => ({ toast: { error: toastError } }))

import { eta, nextFace, setupProgress, useAgents } from './agents'

function setup(
    downloads: SetupState['downloads'],
    phase = 'downloading',
    name?: string
): SetupState {
    return { agent_id: 'scribe', name, phase, message: 'Pulling', downloads }
}

describe('setup progress', () => {
    it('averages the known download fractions from bytes', () => {
        expect(setupProgress(setup([]))).toBeNull()
        expect(
            setupProgress(
                setup([
                    { kind: 'model', label: 'qwen', completed: 50, total: 100 },
                    { kind: 'embedding', label: 'bge', completed: 25, total: 100 },
                ])
            )
        ).toBeCloseTo(0.375)
    })

    it('is indeterminate while every size is unknown', () => {
        expect(
            setupProgress(
                setup([{ kind: 'model', label: 'qwen', completed: 12, total: 0 }])
            )
        ).toBeNull()
    })

    it('reports the agent name when the build carries one', () => {
        expect(setup([]).name).toBeUndefined()
        expect(setup([], 'starting', 'Scribe').name).toBe('Scribe')
    })
})

describe('eta', () => {
    it('is unknown until two samples moved', () => {
        expect(eta(undefined)).toBeNull()
        expect(eta([{ at: 0, progress: 0.2 }])).toBeNull()
        expect(eta([{ at: 1000, progress: 0.2 }, { at: 2000, progress: 0.2 }])).toBeNull()
    })

    it('extrapolates the remaining time from the recent rate', () => {
        // 0.2 → 0.4 over two seconds is 0.1 a second, so 0.6 left is about 6s.
        expect(eta([{ at: 1000, progress: 0.2 }, { at: 3000, progress: 0.4 }])).toBe(6)
    })
})

describe('nextFace', () => {
    const agent = { profile: { style: 'ring', color: 'blue', seed: 'k3f9zq' } as const, avatar_url: 'file://pic' }

    it('changes only what it is given', () => {
        expect(nextFace(agent, { color: 'green' })).toEqual({ profile: { style: 'ring', color: 'green', seed: 'k3f9zq' }, avatar_url: 'file://pic' })
    })

    it('goes back to the agent id when the seed is cleared', () => {
        expect(nextFace(agent, { seed: undefined }).profile).toEqual({ style: 'ring', color: 'blue' })
    })

    it('has no profile at all once nothing is left in it', () => {
        expect(nextFace({ profile: { style: 'beam' }, avatar_url: undefined }, { style: undefined })).toEqual({ profile: null, avatar_url: null })
    })

    it('removes the picture only when asked to', () => {
        expect(nextFace(agent, { avatarUrl: null }).avatar_url).toBeNull()
        expect(nextFace(agent, { style: 'pixel' }).avatar_url).toBe('file://pic')
    })
})

describe('setProfile', () => {
    beforeEach(() => {
        vi.clearAllMocks()
        useAgents.setState({ agents: [{ agent_id: 'scribe', name: 'Scribe', profile: { color: 'red' } }] })
    })

    it('shows the change at once and keeps what the server returns', async () => {
        let done: (v: unknown) => void = () => {}
        updateProfile.mockReturnValueOnce(new Promise((resolve) => (done = resolve)))
        const saving = useAgents.getState().setProfile('scribe', { color: 'green' })
        expect(useAgents.getState().agents[0].profile).toEqual({ color: 'green' })
        done({ profile: { color: 'green' }, avatar_url: null })
        expect(await saving).toBe(true)
        expect(updateProfile).toHaveBeenCalledWith('scribe', { color: 'green', avatar_url: null })
        expect(useAgents.getState().agents[0].profile).toEqual({ color: 'green' })
    })

    it('goes back to the last saved face and says why when the server refuses', async () => {
        updateProfile.mockRejectedValueOnce(new Error('Only the agent’s owner can do that'))
        expect(await useAgents.getState().setProfile('scribe', { style: 'ring' })).toBe(false)
        expect(useAgents.getState().agents[0].profile).toEqual({ color: 'red' })
        expect(toastError).toHaveBeenCalledWith('Couldn’t change the profile', 'Only the agent’s owner can do that')
    })

    it('sends quick changes one after another, each with the whole face', async () => {
        updateProfile.mockImplementation(async (_id: string, body: Record<string, unknown>) => ({ profile: body, avatar_url: null }))
        const first = useAgents.getState().setProfile('scribe', { style: 'beam' })
        const second = useAgents.getState().setProfile('scribe', { color: 'cyan' })
        await Promise.all([first, second])
        expect(updateProfile.mock.calls.map((c) => c[1])).toEqual([
            { color: 'red', style: 'beam', avatar_url: null },
            { color: 'cyan', style: 'beam', avatar_url: null },
        ])
    })

    it('does nothing for an agent it does not know', async () => {
        expect(await useAgents.getState().setProfile('ghost', { color: 'red' })).toBe(false)
        expect(updateProfile).not.toHaveBeenCalled()
    })
})
