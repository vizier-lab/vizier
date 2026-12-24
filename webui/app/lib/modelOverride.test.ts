import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest'
import { chatChoicePayload, readChatChoice, writeChatChoice, type ModelOverridePreferenceKey } from './modelOverride'

const stored = new Map<string, string>()
const storage = {
    getItem: (key: string) => stored.get(key) ?? null,
    setItem: (key: string, value: string) => { stored.set(key, value) },
    removeItem: (key: string) => { stored.delete(key) },
    clear: () => stored.clear(),
}
Object.defineProperty(globalThis, 'localStorage', { configurable: true, value: storage })

afterEach(() => vi.restoreAllMocks())

const key: ModelOverridePreferenceKey = { userId: 'user.1', agentId: 'agent', channelId: 'vizier-webui', topicId: 'topic/a' }

beforeEach(() => storage.clear())

describe('model override preference', () => {
    it('reads and writes a complete model id and Agent default', () => {
        const choice = { model: { provider: 'opencode', model: 'deepseek/deepseek-flash' } }
        expect(readChatChoice(key)).toBeNull()
        writeChatChoice(key, choice)
        expect(readChatChoice(key)).toEqual(choice)
        writeChatChoice(key, null)
        expect(readChatChoice(key)).toBeNull()
    })

    it('builds a request payload without splitting or normalizing the model id', () => {
        expect(chatChoicePayload({ model: { provider: 'opencode', model: 'deepseek/deepseek-flash' } })).toEqual({
            model_override: { provider: 'opencode', model: 'deepseek/deepseek-flash' },
        })
        expect(chatChoicePayload(null)).toEqual({})
    })

    it('keeps an effort with a model or alone, and nothing as Agent default', () => {
        writeChatChoice(key, { effort: 'high' })
        expect(readChatChoice(key)).toEqual({ effort: 'high' })
        expect(chatChoicePayload({ effort: 'high' })).toEqual({ effort_override: 'high' })
        writeChatChoice(key, {})
        expect(readChatChoice(key)).toBeNull()
        storage.setItem('vizier.chat.model.user.1.agent.vizier-webui.topic%2Fa', '{"effort":"loud"}')
        expect(readChatChoice(key)).toBeNull()
    })

    it('reads a model saved before an effort could be chosen', () => {
        const model = { provider: 'openai', model: 'gpt-luna' }
        storage.setItem('vizier.chat.model.user.1.agent.vizier-webui.topic%2Fa', JSON.stringify(model))
        expect(readChatChoice(key)).toEqual({ model })
    })

    it('isolates users, channels and topics', () => {
        writeChatChoice(key, { model: { provider: 'openai', model: 'gpt-luna' } })
        expect(readChatChoice({ ...key, userId: 'other' })).toBeNull()
        expect(readChatChoice({ ...key, channelId: 'app__ap_1' })).toBeNull()
        expect(readChatChoice({ ...key, topicId: 'other' })).toBeNull()
    })

    it('treats malformed stored values and unavailable storage as Agent default', () => {
        storage.setItem('vizier.chat.model.user%2E1.agent.vizier-webui.topic%2Fa', '{')
        expect(readChatChoice(key)).toBeNull()
        vi.spyOn(storage, 'getItem').mockImplementation(() => { throw new Error('blocked') })
        expect(readChatChoice(key)).toBeNull()
    })
})
