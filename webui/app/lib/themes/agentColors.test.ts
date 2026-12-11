// lint-tokens-exempt: colour values are the test data.
import { AGENT_SLOTS, dotColor, dotContrast, themeEnds } from '@vizier/design/agent-face'
import { describe, expect, it } from 'vitest'
import { AGENT_ROLES, agentRole, fitAgentColor } from './agentColors'
import { contrast } from './color'
import { derive } from './derive'
import { PRESETS } from './presets'
import type { Appearance, Hex, Keys, Variant } from './roles'

const variants = PRESETS.flatMap((scheme) =>
    (['light', 'dark'] as Appearance[]).flatMap((appearance) => (scheme[appearance] ? [{ name: `${scheme.name} ${appearance}`, variant: scheme[appearance] as Variant }] : [])),
)

describe('agent colors in every scheme', () => {
    it('has a variant to check for each preset', () => {
        expect(variants.length).toBeGreaterThanOrEqual(20)
    })

    // The dots on a face are the theme's lightest color, or its darkest when the lightest would not
    // be seen. Every slot of every scheme, in both modes, must leave one of them 3:1 on the shade.
    it.each(variants)('gives $name dots that are seen on all eight slots', ({ variant }) => {
        for (const slot of AGENT_SLOTS) {
            const shade = variant.roles[agentRole(slot)]
            expect(shade, slot).toMatch(/^#[0-9a-f]{6}$/)
            expect(dotContrast(shade, variant.roles['bg/ground'], variant.roles['text/default']), `${slot} ${shade}`).toBeGreaterThanOrEqual(3)
        }
    })

    it.each(variants)('keeps the eight slots of $name apart', ({ variant }) => {
        const shades = AGENT_ROLES.map((role) => variant.roles[role])
        expect(new Set(shades).size).toBe(8)
    })
})

describe('deriving the slots', () => {
    const keys = (content: Hex, text: Hex): Keys => ({ content, frame: content, text, accent: text, live: '#059669', retrying: '#a86a12', failed: '#c8371d' })

    it('gives a scheme made from keys alone eight slots that pass', () => {
        for (const [content, text] of [
            ['#ffffff', '#111114'],
            ['#0b0b0c', '#ededef'],
            ['#eff1f5', '#4c4f69'],
            ['#fdf6e3', '#586e75'],
            ['#002b36', '#93a1a1'],
        ] as const) {
            const roles = derive(keys(content, text))
            for (const slot of AGENT_SLOTS) {
                expect(dotContrast(roles[agentRole(slot)], content, text), `${content} ${slot}`).toBeGreaterThanOrEqual(3)
            }
        }
    })

    it('moves a shade in lightness only, and only when it has to', () => {
        // A mid olive on the Latte ground has neither end at 3:1; a clearly lighter or darker one already passes.
        const [ground, text] = ['#eff1f5', '#4c4f69']
        const mid = '#a89a40'
        expect(dotContrast(mid, ground, text)).toBeLessThan(3)
        const fitted = fitAgentColor(mid, ground, text)
        expect(dotContrast(fitted, ground, text)).toBeGreaterThanOrEqual(3)
        expect(fitted).not.toBe(mid)
        expect(fitAgentColor('#2a8f5a', '#ffffff', '#111114')).toBe('#2a8f5a')
    })

    it('flips the dots to the darkest where the lightest would not be seen', () => {
        const { light, dark } = themeEnds({ ground: '#ffffff', text: '#111114' })
        expect(contrast(dotColor('#e0b000', light, dark), '#e0b000')).toBeGreaterThanOrEqual(3)
        expect(dotColor('#e0b000', light, dark)).toBe(dark)
    })
})
