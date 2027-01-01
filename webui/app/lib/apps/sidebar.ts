// What an app's page says its sidebar holds, checked before anything draws it.

import { iconNames, type AppSidebarDescription, type AppSidebarEvent, type AppSidebarFilter, type AppSidebarRow, type IconName } from '@vizier/design'
import { z } from 'zod'

const LIMITS = { rows: 200, foot: 4, filters: 2, groups: 20, options: 100, text: 60, id: 64 } as const

const option = z.object({ value: z.string(), label: z.string() })
const row = z.object({
    id: z.string().min(1),
    label: z.string(),
    icon: z.string().optional(),
    fact: z.union([z.string(), z.number()]).optional(),
    due: z.number().int().nonnegative().optional(),
})
const schema = z.object({
    context: z.object({ id: z.string().min(1), label: z.string(), value: z.string(), options: z.array(option) }).optional(),
    search: z.object({ placeholder: z.string(), value: z.string().optional() }).optional(),
    action: row.optional(),
    rows: z.array(row).optional(),
    groups: z
        .array(z.object({ id: z.string().min(1), label: z.string(), add: z.object({ id: z.string().min(1), label: z.string() }).optional(), rows: z.array(row) }))
        .optional(),
    filters: z
        .array(
            z.discriminatedUnion('type', [
                z.object({ id: z.string().min(1), label: z.string(), type: z.literal('switch'), value: z.boolean() }),
                z.object({ id: z.string().min(1), label: z.string(), type: z.literal('select'), value: z.string(), options: z.array(option) }),
            ])
        )
        .optional(),
    foot: z.array(row).optional(),
    status: z.string().optional(),
    current: z.string().optional(),
})

export type ParsedSidebar = {
    /** `null` takes the sidebar away; `undefined` means nothing could be read, so nothing changes. */
    sidebar: AppSidebarDescription | null | undefined
    /** What was left out, and why, for the page's maker. */
    problems: string[]
}

export function parseSidebar(value: unknown): ParsedSidebar {
    if (value === null) return { sidebar: null, problems: [] }
    const read = schema.safeParse(value)
    if (!read.success) {
        const issue = read.error.issues[0]
        return { sidebar: undefined, problems: [`The sidebar was not understood at ${issue.path.join('.') || 'the top'}: ${issue.message}`] }
    }
    const problems: string[] = []
    const over = (what: string) => {
        const said = `The sidebar left out ${what}.`
        if (!problems.includes(said)) problems.push(said)
    }
    const fits = (what: string, id: string, ...texts: string[]) => {
        if (id.length <= LIMITS.id && texts.every((t) => t.length <= LIMITS.text)) return true
        over(`${what} whose text is longer than ${LIMITS.text} characters or whose id is longer than ${LIMITS.id}`)
        return false
    }
    const first = <T>(items: T[], most: number, what: string) => {
        if (items.length > most) over(`${what} past the first ${most}`)
        return items.slice(0, most)
    }

    let room: number = LIMITS.rows
    const toRow = ({ icon, fact, due, id, label }: z.infer<typeof row>): AppSidebarRow => ({
        id,
        label,
        ...(icon && iconNames.includes(icon as IconName) ? { icon: icon as IconName } : {}),
        // A row has one of the two; what needs attention wins.
        ...(due !== undefined ? { due } : fact !== undefined ? { fact } : {}),
    })
    const checkedRows = (rows: z.infer<typeof row>[]) => rows.filter((r) => fits('a row', r.id, r.label, String(r.fact ?? ''))).map(toRow)
    const takeRows = (rows: z.infer<typeof row>[]) => {
        const kept = checkedRows(rows)
        if (kept.length > room) over(`rows past the first ${LIMITS.rows}`)
        const taken = kept.slice(0, room)
        room -= taken.length
        return taken
    }

    const { context, search, action, rows, groups, filters, foot, status, current } = read.data
    const sidebar: AppSidebarDescription = {}
    if (context && fits('the context', context.id, context.label, context.value))
        sidebar.context = { ...context, options: first(context.options.filter((o) => fits('an option', o.value, o.label)), LIMITS.options, 'options') }
    if (search && fits('the search', '', search.placeholder)) sidebar.search = search
    if (action) sidebar.action = checkedRows([action])[0]
    if (rows) sidebar.rows = takeRows(rows)
    if (groups)
        sidebar.groups = first(
            groups.filter((g) => fits('a group', g.id, g.label) && (!g.add || fits('a group', g.add.id, g.add.label))),
            LIMITS.groups,
            'groups'
        ).map((g) => ({ id: g.id, label: g.label, ...(g.add ? { add: g.add } : {}), rows: takeRows(g.rows) }))
    if (filters)
        sidebar.filters = first(
            filters.filter((f) => fits('a filter', f.id, f.label)),
            LIMITS.filters,
            'filters'
        ).map((f): AppSidebarFilter =>
            f.type === 'switch' ? f : { ...f, options: first(f.options.filter((o) => fits('an option', o.value, o.label)), LIMITS.options, 'options') }
        )
    if (foot) sidebar.foot = first(checkedRows(foot), LIMITS.foot, 'foot rows')
    if (status !== undefined && fits('the status', '', status)) sidebar.status = status
    if (current !== undefined) sidebar.current = current
    return { sidebar, problems }
}

/** The label of the row a description says is current. */
export function currentLabel({ current, action, rows = [], groups = [], foot = [] }: AppSidebarDescription): string | undefined {
    if (current === undefined) return undefined
    return [...(action ? [action] : []), ...rows, ...groups.flatMap((g) => g.rows), ...foot].find((r) => r.id === current)?.label
}

const eventSchema = z.discriminatedUnion('type', [
    z.object({ type: z.literal('select'), id: z.string() }),
    z.object({ type: z.literal('add'), id: z.string() }),
    z.object({ type: z.literal('search'), value: z.string() }),
    z.object({ type: z.literal('context'), id: z.string(), value: z.string() }),
    z.object({ type: z.literal('filter'), id: z.string(), value: z.union([z.boolean(), z.string()]) }),
])

/** An event a person could make in the sidebar as it is drawn, or why they couldn't. */
export function checkEvent(sidebar: AppSidebarDescription, value: unknown): AppSidebarEvent | string {
    const read = eventSchema.safeParse(value)
    if (!read.success) return 'event must be select, add, search, context or filter, with the id or value it needs'
    const event = read.data
    const { context, search, action, rows = [], groups = [], filters = [], foot = [] } = sidebar
    const has = {
        select: () => [...(action ? [action] : []), ...rows, ...groups.flatMap((g) => g.rows), ...foot].some((r) => 'id' in event && r.id === event.id),
        add: () => groups.some((g) => 'id' in event && g.add?.id === event.id),
        search: () => !!search,
        context: () => 'value' in event && 'id' in event && context?.id === event.id && context.options.some((o) => o.value === event.value),
        filter: () =>
            filters.some(
                (f) =>
                    'value' in event &&
                    'id' in event &&
                    f.id === event.id &&
                    (f.type === 'switch' ? typeof event.value === 'boolean' : f.options.some((o) => o.value === event.value))
            ),
    }
    return has[event.type]() ? event : `the sidebar has nothing for this ${event.type}; read it again with app_test_read`
}
