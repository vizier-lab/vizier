import { renderToString } from 'react-dom/server'
import { describe, expect, it } from 'vitest'
import { Composer } from './Composer'

/** A chat with an agent that can speak, drawn as the chat draws it. */
const draw = () =>
    renderToString(
        <Composer
            agentId="oz"
            agentName="Archivist"
            sttEnabled
            ttsEnabled
            busy={false}
            context={{ used: 1000, window: 200000 }}
            onSend={() => {}}
            onSendAudio={() => {}}
            onCommand={() => {}}
            onStop={() => {}}
        />
    )

describe("the composer's own controls", () => {
    it('draws the tool row left to right: attach, slash, mic, speaker, context, then Send', () => {
        const html = draw()
        // Document order is the drawn order: the row is one flex line.
        const at = [
            'Attach files',
            'Skills',
            'Record a voice message',
            'Ask for a spoken reply',
            'Context used',
            'Send',
        ].map((label) => html.indexOf(`aria-label="${label}"`))
        expect(at.every((i) => i > -1)).toBe(true)
        expect(at).toEqual([...at].sort((a, b) => a - b))
    })
})
