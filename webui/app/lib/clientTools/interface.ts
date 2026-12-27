// The `interface` client tools: an agent changing how this person's WebUI or desktop app looks.
// One category for every interface customization, so later ones (density, layout…) join it.
// Changes stay on this device, in the same storage the Appearance settings use. The calls draw
// nothing in the reply: the change itself is what the person sees.

import type { ClientCategoryDeclaration } from '../../api/frames'
import type { ClientToolRegistration } from '../clientTools'
import { SCENES } from '@vizier/design/scenes'
import { MIN_STRENGTH, PICTURE_KINDS } from '../background'
import { KEY_COLORS } from '../themes/roles'

export const INTERFACE_CATEGORY: ClientCategoryDeclaration = {
    name: 'interface',
    description:
        "Change how this person's Vizier interface looks and behaves. Changes apply to the browser or desktop app they are chatting from, on this device only, and stay after a reload.",
}

const themes = () => import('./interfaceThemes')
const backgrounds = () => import('./interfaceBackground')

const COLOR = { type: 'string', description: 'A color as #rrggbb.' }

const VARIANT = {
    type: 'object',
    additionalProperties: false,
    properties: {
        keys: {
            type: 'object',
            additionalProperties: false,
            description:
                'Key colors; every other color is derived from them. content: the main background. frame: the sidebar and window frame. text: body text. accent: primary buttons, the selected row and tab, links and the focus ring, and it tints cards and lines toward its hue; a grey accent keeps the interface grey. live, retrying, failed: status colors. A missing key comes from Vizier\'s own palette.',
            properties: Object.fromEntries(KEY_COLORS.map((key) => [key, COLOR])),
        },
        roles: {
            type: 'object',
            description:
                'Exact colors for single roles, overriding what the keys derive, by the role names get_theme returns (for example "bg/surface", "code/keyword"). hue/1 to hue/5 are the palette\'s own colors, which give each agent\'s sigil and each tool category a color: set them for a colorful theme, or they are derived from the accent. A role set here keeps its color when a key changes later.',
            additionalProperties: COLOR,
        },
    },
}

const PROBLEMS = { type: 'array', items: { type: 'string' }, description: 'Color pairs that are hard to read, by variant. Fix them or tell the person.' }

const CURRENT = {
    type: 'object',
    description: 'The theme on screen now.',
    properties: {
        id: { type: 'string' },
        name: { type: 'string' },
        mode: { type: 'string', enum: ['system', 'light', 'dark'] },
        showing: { type: 'string', enum: ['light', 'dark'], description: 'The variant on screen.' },
    },
}

const BACKGROUND = {
    type: 'object',
    description: 'The background now.',
    properties: {
        background: { type: 'string', description: 'A built-in id, "picture" for the person\'s own picture, or "none".' },
        picture: {
            type: 'object',
            description: 'The picture kept on this device, if there is one, shown or not. missing: the browser has cleared it.',
            properties: { name: { type: 'string' }, width: { type: 'integer' }, height: { type: 'integer' }, animated: { type: 'boolean' }, missing: { type: 'boolean' } },
        },
        show_on: { type: 'string', enum: ['home_and_chats', 'home'] },
        look: { type: 'string', enum: ['photo', 'dots'] },
        strength: { type: 'number' },
        play: { type: 'boolean' },
        position: { type: 'object', properties: { x: { type: 'number' }, y: { type: 'number' } } },
    },
}

export const INTERFACE_TOOLS: ClientToolRegistration[] = [
    {
        definition: {
            name: 'list_themes',
            category: INTERFACE_CATEGORY.name,
            description: 'List the color themes this person can use (built-in and their own) and which one is on screen.',
            input_schema: { type: 'object', properties: {} },
            output_schema: {
                type: 'object',
                properties: {
                    current: CURRENT,
                    themes: {
                        type: 'array',
                        items: {
                            type: 'object',
                            properties: {
                                id: { type: 'string' },
                                name: { type: 'string' },
                                kind: { type: 'string', enum: ['preset', 'custom'], description: 'Only custom themes can be changed.' },
                                appearances: { type: 'array', items: { type: 'string', enum: ['light', 'dark'] } },
                            },
                        },
                    },
                    custom_count: { type: 'integer' },
                    custom_limit: { type: 'integer' },
                },
            },
        },
        handle: async () => (await themes()).listThemes(),
    },
    {
        definition: {
            name: 'get_theme',
            category: INTERFACE_CATEGORY.name,
            description: "One theme's colors: its key colors and every role, for each variant it has. Use it to start a new theme from an existing one.",
            input_schema: {
                type: 'object',
                properties: { id: { type: 'string', description: 'The theme id from list_themes. Defaults to the theme on screen.' } },
            },
            output_schema: {
                type: 'object',
                properties: {
                    id: { type: 'string' },
                    name: { type: 'string' },
                    kind: { type: 'string', enum: ['preset', 'custom'] },
                    appearances: { type: 'array', items: { type: 'string' } },
                    light: { type: 'object', description: 'keys and roles, if the theme has a light variant.' },
                    dark: { type: 'object', description: 'keys and roles, if the theme has a dark variant.' },
                    problems: PROBLEMS,
                },
            },
        },
        handle: async (args) => (await themes()).getTheme(args),
    },
    {
        definition: {
            name: 'create_theme',
            category: INTERFACE_CATEGORY.name,
            description:
                'Create a custom color theme with a light variant, a dark variant or both. Usually only the key colors are needed. A theme with one variant always shows it, whatever the light/dark mode.',
            input_schema: {
                type: 'object',
                required: ['name'],
                properties: {
                    name: { type: 'string', description: 'Unique among all themes, 1 to 40 characters.' },
                    light: VARIANT,
                    dark: VARIANT,
                    apply: { type: 'boolean', description: 'Put the theme on screen once created. Default false.' },
                },
            },
            output_schema: {
                type: 'object',
                properties: { id: { type: 'string' }, name: { type: 'string' }, applied: { type: 'boolean' }, problems: PROBLEMS, current: CURRENT },
            },
        },
        handle: async (args) => (await themes()).createTheme(args),
    },
    {
        definition: {
            name: 'update_theme',
            category: INTERFACE_CATEGORY.name,
            description:
                "Change one of this person's custom themes: rename it, change colors, or add the variant it lacks. Only the colors given change; colors derived from a changed key follow it. Built-in themes can't be changed.",
            input_schema: {
                type: 'object',
                required: ['id'],
                properties: {
                    id: { type: 'string', description: 'A custom theme id from list_themes.' },
                    name: { type: 'string' },
                    light: VARIANT,
                    dark: VARIANT,
                },
            },
            output_schema: { type: 'object', properties: { id: { type: 'string' }, name: { type: 'string' }, problems: PROBLEMS, current: CURRENT } },
        },
        handle: async (args) => (await themes()).updateTheme(args),
    },
    {
        definition: {
            name: 'apply_theme',
            category: INTERFACE_CATEGORY.name,
            description: 'Put a theme on screen, set light, dark or system mode, or both. The id "vizier" is the default theme.',
            input_schema: {
                type: 'object',
                properties: {
                    id: { type: 'string', description: 'The theme id from list_themes.' },
                    mode: { type: 'string', enum: ['system', 'light', 'dark'], description: 'system follows the device.' },
                },
            },
            output_schema: { type: 'object', properties: { current: CURRENT } },
        },
        handle: async (args) => (await themes()).applyTheme(args),
    },
    {
        definition: {
            name: 'get_background',
            category: INTERFACE_CATEGORY.name,
            description: 'What is behind this person\'s Home and chats now, and the built-in animated backgrounds they can have.',
            input_schema: { type: 'object', properties: {} },
            output_schema: {
                type: 'object',
                properties: {
                    current: BACKGROUND,
                    built_in: {
                        type: 'array',
                        items: { type: 'object', properties: { id: { type: 'string' }, name: { type: 'string' }, description: { type: 'string' } } },
                    },
                },
            },
        },
        handle: async () => (await backgrounds()).getBackground(),
    },
    {
        definition: {
            name: 'set_background',
            category: INTERFACE_CATEGORY.name,
            description: `Put a background behind this person's Home and chats: a built-in animated one, drawn in the theme's own colors, or a picture from this conversation. Only what is given changes. A picture's brightness is fitted to the theme so text stays readable; it keeps its colors, so it need not be made darker or lighter first. It replaces the picture they had, which can't be brought back.`,
            input_schema: {
                type: 'object',
                additionalProperties: false,
                properties: {
                    background: {
                        type: 'string',
                        enum: ['none', 'picture', ...SCENES.map((s) => s.id)],
                        description: `${SCENES.map((s) => `${s.id}: ${s.about}`).join('. ')}. picture: the picture they already have. none: the plain page.`,
                    },
                    file: { type: 'string', description: `Instead of background: the name of a file in this conversation, sent by the person or saved by you. ${PICTURE_KINDS}, up to 20 MB. Wide ones of 1920 px or more look best.` },
                    show_on: { type: 'string', enum: ['home_and_chats', 'home'] },
                    look: { type: 'string', enum: ['photo', 'dots'], description: "A picture only. dots draws it in dots, in the theme's greys." },
                    strength: { type: 'number', minimum: MIN_STRENGTH, maximum: 100, description: '100 is full; less fades it into the page.' },
                    play: { type: 'boolean', description: 'false holds an animation still.' },
                    position: {
                        type: 'object',
                        additionalProperties: false,
                        required: ['x', 'y'],
                        description: 'A picture only: which part stays in view when it is cropped, 0 to 1 from the left and from the top.',
                        properties: { x: { type: 'number', minimum: 0, maximum: 1 }, y: { type: 'number', minimum: 0, maximum: 1 } },
                    },
                },
            },
            output_schema: { type: 'object', properties: { current: BACKGROUND } },
        },
        handle: async (args, ctx) => (await backgrounds()).setBackground(args, ctx),
    },
]
