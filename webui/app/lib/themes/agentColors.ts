// The eight colors an owner can give an agent's face, derived for a scheme and fitted so the dots
// drawn on them are always seen. The rule for the dots lives in design (`agentFace.ts`) and this
// module only meets it.
import { AGENT_SLOTS, DOT_CONTRAST, dotContrast, type AgentSlot } from '@vizier/design/agent-face'
import { hexToOklch, oklchToHex, withLightness } from './color'
import type { Hex, Role } from './roles'

/** The role of a slot. */
export const agentRole = (slot: AgentSlot): Role => `agent/${slot}`

export const AGENT_ROLES: readonly Role[] = AGENT_SLOTS.map(agentRole)

// Where each slot sits on the OKLCH hue wheel; the base16 accents' own order and spacing.
const HUE: Record<AgentSlot, number> = { red: 25, orange: 55, yellow: 95, green: 150, cyan: 200, blue: 255, purple: 295, magenta: 345 }
const LIGHT_L = 0.58
const DARK_L = 0.72
const CHROMA = 0.15
// A palette hue this grey is the faint text, which is how a scheme without a palette reads.
const PALETTE_CHROMA = 0.04

/**
 * The shade moved in lightness, as little as possible, until the theme's dots reach 3:1 on it.
 * Hue and chroma stay, so a slot is still the color it was named for.
 */
export function fitAgentColor(shade: Hex, ground: Hex, text: Hex): Hex {
    if (dotContrast(shade, ground, text) >= DOT_CONTRAST) return shade
    const { l } = hexToOklch(shade)
    for (let step = 0.01; step <= 0.7; step += 0.01) {
        for (const next of [l + step, l - step]) {
            if (next < 0.04 || next > 0.98) continue
            const candidate = withLightness(shade, next)
            if (dotContrast(candidate, ground, text) >= DOT_CONTRAST) return candidate
        }
    }
    return shade
}

/**
 * The eight slots for one variant, from what it already has: a palette gives them its own
 * lightness and chroma, so a pastel theme gets pastel faces; a scheme without one gets Vizier's.
 */
export function agentColorsFor(roles: Record<Role, Hex>): Partial<Record<Role, Hex>> {
    const ground = roles['bg/ground']
    const text = roles['text/default']
    const dark = hexToOklch(ground).l < hexToOklch(text).l
    const palette = (['hue/1', 'hue/2', 'hue/3', 'hue/4', 'hue/5'] as const).map((role) => hexToOklch(roles[role]))
    const coloured = palette.some((hue) => hue.c >= PALETTE_CHROMA)
    const mean = (pick: (hue: { l: number; c: number }) => number) => palette.reduce((sum, hue) => sum + pick(hue), 0) / palette.length
    const l = coloured ? mean((hue) => hue.l) : dark ? DARK_L : LIGHT_L
    const c = coloured ? Math.min(0.2, Math.max(0.08, mean((hue) => hue.c))) : CHROMA
    return Object.fromEntries(AGENT_SLOTS.map((slot) => [agentRole(slot), fitAgentColor(oklchToHex({ l, c, h: HUE[slot] }), ground, text)])) as Partial<Record<Role, Hex>>
}
