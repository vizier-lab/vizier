import type { Bundle, GraphDto } from '../api/endpoints/memory'

/** How many bundles the map draws: more than this and the dots run into each other. */
export const ON_MAP = 40

/** The largest bundles as dots, the links between them as lines. Only the first `named` carry their name all the time. */
export function bundleMap(bundles: Bundle[], graph: GraphDto, named: number) {
    const shown = bySize(bundles).slice(0, ON_MAP)
    const names = new Set(shown.map((b) => b.name))
    return {
        nodes: shown.map((b, i) => ({ id: b.name, label: b.name, weight: Math.max(1, b.concept_count), quiet: i >= named })),
        edges: graph.edges.filter((e) => !e.broken && names.has(e.source) && names.has(e.target)).map((e) => ({ from: e.source, to: e.target })),
    }
}

/** How many documents a bundle's map draws. */
export const DOCS_ON_MAP = 80

/** One bundle's documents as dots, larger the more they are linked, and the links between them. What they link to in other bundles is left out. */
export function documentMap(graph: GraphDto, named: number) {
    const outside = new Set(graph.nodes.filter((n) => n.boundary).map((n) => n.slug))
    const links = graph.edges.filter((e) => !e.broken && e.source !== e.target && !outside.has(e.target))
    const linked = new Map<string, number>()
    for (const e of links) for (const slug of [e.source, e.target]) linked.set(slug, (linked.get(slug) ?? 0) + 1)
    const weight = (slug: string) => 1 + (linked.get(slug) ?? 0)
    const docs = graph.nodes.filter((n) => !n.boundary)
    const shown = [...docs].sort((a, b) => weight(b.slug) - weight(a.slug) || a.title.localeCompare(b.title)).slice(0, DOCS_ON_MAP)
    const slugs = new Set(shown.map((n) => n.slug))
    return {
        nodes: shown.map((n, i) => ({ id: n.slug, label: n.title || n.slug, weight: weight(n.slug), quiet: i >= named })),
        edges: links.filter((e) => slugs.has(e.source) && slugs.has(e.target)).map((e) => ({ from: e.source, to: e.target })),
        total: docs.length,
    }
}

export const bySize = (bundles: Bundle[]) => [...bundles].sort((a, b) => b.concept_count - a.concept_count || a.name.localeCompare(b.name))
