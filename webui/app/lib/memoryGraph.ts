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

export const bySize = (bundles: Bundle[]) => [...bundles].sort((a, b) => b.concept_count - a.concept_count || a.name.localeCompare(b.name))
