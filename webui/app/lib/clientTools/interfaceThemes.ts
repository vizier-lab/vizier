// The work behind the `interface` theme tools, loaded only when an agent calls one, so the colour
// maths stays out of the first page load. Everything goes through the appearance store, the same
// path the theme editor takes, so its limits and name rules hold for an agent too.

import { z } from 'zod'
import { useAppearance } from '../../stores/appearance'
import { resolvePaint } from '../themes/apply'
import { normalizeHex } from '../themes/color'
import { colorProblems } from '../themes/contrast'
import { completeKeys, newCustomId } from '../themes/customs'
import { makeVariant, overrideRole, setKey } from '../themes/derive'
import {
    isRole,
    KEY_COLORS,
    MAX_CUSTOM_SCHEMES,
    type Appearance,
    type Hex,
    type KeyColor,
    type Role,
    type Scheme,
    type Variant,
} from '../themes/roles'

const APPEARANCES = ['light', 'dark'] as const

const COLORS = z.record(z.string(), z.string())
const VARIANT_INPUT = z.object({ keys: COLORS.optional(), roles: COLORS.optional() }).strict()
type VariantInput = z.infer<typeof VARIANT_INPUT>

const GET_INPUT = z.object({ id: z.string().optional() })
const CREATE_INPUT = z.object({ name: z.string(), light: VARIANT_INPUT.optional(), dark: VARIANT_INPUT.optional(), apply: z.boolean().optional() })
const UPDATE_INPUT = z.object({ id: z.string(), name: z.string().optional(), light: VARIANT_INPUT.optional(), dark: VARIANT_INPUT.optional() })
const APPLY_INPUT = z.object({ id: z.string().optional(), mode: z.enum(['system', 'light', 'dark']).optional() })

/** Arguments the agent sent, checked; the message says what to fix. */
function parse<T>(schema: z.ZodType<T>, args: Record<string, unknown>): T {
    const result = schema.safeParse(args)
    if (result.success) return result.data
    const issue = result.error.issues[0]
    throw new Error(`${issue.path.join('.') || 'arguments'}: ${issue.message}`)
}

async function loaded() {
    await useAppearance.getState().load()
    return useAppearance.getState()
}

const allSchemes = () => {
    const { presets, customs } = useAppearance.getState()
    return [...presets, ...customs]
}

function findScheme(id: string): Scheme {
    const scheme = allSchemes().find((s) => s.id === id)
    if (!scheme) throw new Error(`no theme has the id "${id}"; list_themes gives them`)
    return scheme
}

const appearancesOf = (scheme: Scheme): Appearance[] => APPEARANCES.filter((a) => scheme[a])

/** One colour map, every name known and every value a colour, as lowercase #rrggbb. */
function colors<N extends string>(raw: Record<string, string> | undefined, known: (name: string) => name is N, where: string, hint: string): Partial<Record<N, Hex>> {
    const out: Partial<Record<N, Hex>> = {}
    for (const [name, value] of Object.entries(raw ?? {})) {
        if (!known(name)) throw new Error(`${where}: "${name}" isn't a ${hint}`)
        const hex = normalizeHex(value)
        if (!hex) throw new Error(`${where}.${name}: "${value}" isn't a color; use #rrggbb`)
        out[name] = hex
    }
    return out
}

const isKey = (name: string): name is KeyColor => (KEY_COLORS as readonly string[]).includes(name)

function readInput(input: VariantInput, where: string) {
    return {
        keys: colors(input.keys, isKey, `${where}.keys`, `key color; use ${KEY_COLORS.join(', ')}`),
        roles: colors(input.roles, isRole, `${where}.roles`, 'role; get_theme lists them'),
    }
}

/** A new variant: missing keys come from Vizier's own, and a given role holds when a key changes later. */
function newVariant(input: VariantInput, appearance: Appearance): Variant {
    const { keys, roles } = readInput(input, appearance)
    let variant = makeVariant(completeKeys(keys, roles, appearance))
    for (const [role, hex] of Object.entries(roles) as [Role, Hex][]) variant = overrideRole(variant, role, hex)
    return variant
}

function patchVariant(variant: Variant, input: VariantInput, appearance: Appearance): Variant {
    const { keys, roles } = readInput(input, appearance)
    let next = variant
    for (const [key, hex] of Object.entries(keys) as [KeyColor, Hex][]) next = setKey(next, key, hex)
    for (const [role, hex] of Object.entries(roles) as [Role, Hex][]) next = overrideRole(next, role, hex)
    return next
}

/** What would be hard to read, so the agent can fix it or tell the person. */
const problemsOf = (scheme: Scheme): string[] =>
    appearancesOf(scheme).flatMap((a) => colorProblems(scheme[a]!.roles).map((p) => `${a}: ${p.message}`))

const summary = (scheme: Scheme) => ({ id: scheme.id, name: scheme.name, kind: scheme.kind, appearances: appearancesOf(scheme) })

function current() {
    const { schemeId, mode, paint, deviceIsDark } = useAppearance.getState()
    const scheme = allSchemes().find((s) => s.id === schemeId)
    return { id: schemeId, name: scheme?.name ?? schemeId, mode, showing: resolvePaint(paint, mode, deviceIsDark).appearance }
}

function save(scheme: Scheme) {
    const problem = useAppearance.getState().saveCustom(scheme)
    if (problem) throw new Error(problem)
}

export async function listThemes() {
    const { customs } = await loaded()
    return { current: current(), themes: allSchemes().map(summary), custom_count: customs.length, custom_limit: MAX_CUSTOM_SCHEMES }
}

export async function getTheme(args: Record<string, unknown>) {
    const { id } = parse(GET_INPUT, args)
    const { schemeId } = await loaded()
    const scheme = findScheme(id ?? schemeId)
    const part = (variant?: Variant) => variant && { keys: variant.keys, roles: variant.roles }
    return { ...summary(scheme), light: part(scheme.light), dark: part(scheme.dark), problems: problemsOf(scheme) }
}

export async function createTheme(args: Record<string, unknown>) {
    const input = parse(CREATE_INPUT, args)
    if (!input.light && !input.dark) throw new Error('give light, dark or both')
    await loaded()
    const scheme: Scheme = {
        id: newCustomId(),
        name: input.name,
        kind: 'custom',
        ...(input.light && { light: newVariant(input.light, 'light') }),
        ...(input.dark && { dark: newVariant(input.dark, 'dark') }),
    }
    save(scheme)
    if (input.apply) useAppearance.getState().select(scheme.id)
    return { id: scheme.id, name: scheme.name.trim(), applied: !!input.apply, problems: problemsOf(scheme), current: current() }
}

export async function updateTheme(args: Record<string, unknown>) {
    const input = parse(UPDATE_INPUT, args)
    await loaded()
    const existing = findScheme(input.id)
    if (existing.kind !== 'custom') throw new Error(`"${existing.name}" is a built-in theme and can't be changed; create a theme instead`)
    let scheme: Scheme = { ...existing, ...(input.name !== undefined && { name: input.name }) }
    for (const appearance of APPEARANCES) {
        const given = input[appearance]
        if (!given) continue
        const variant = scheme[appearance]
        scheme = { ...scheme, [appearance]: variant ? patchVariant(variant, given, appearance) : newVariant(given, appearance) }
    }
    save(scheme)
    return { id: scheme.id, name: scheme.name.trim(), problems: problemsOf(scheme), current: current() }
}

export async function applyTheme(args: Record<string, unknown>) {
    const { id, mode } = parse(APPLY_INPUT, args)
    if (id === undefined && mode === undefined) throw new Error('give id, mode or both')
    await loaded()
    if (id !== undefined) useAppearance.getState().select(findScheme(id).id)
    if (mode !== undefined) useAppearance.getState().setMode(mode)
    return { current: current() }
}
