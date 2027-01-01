// The WebUI's client tool extension API.
//
// A client tool is declared on every request the WebUI sends, called by the agent from its
// scripts, answered here by `handle`, and drawn in the reply bubble by `render`, live and on
// reload. The WebUI's own tools (`render_interactive_ui`) register through this same API; an
// extension adds its own the same way.

import type { ReactNode } from 'react'
import type {
  ClientCallView,
  ClientCategoryDeclaration,
  ClientToolCallFrame,
  ClientToolDeclaration,
} from '../api/frames'

export type ClientToolDefinition = ClientToolDeclaration
export type { ClientCallView }

export interface ClientCallContext {
  callId: string
  agentId: string
  topicId: string
  /** Start an agent turn from this call (protocol §5). Throttled by the caller's own rules. */
  sendEvent(text: string, data?: unknown): void
  /** Save this call's state (protocol §6). */
  saveState(state: unknown): void
  /** Aborted when the call is cancelled: Stop, a timeout, or remote mode turned off. */
  signal?: AbortSignal
  /** The call was made for a message from another device. */
  lent?: boolean
}

/** The calls of one category in one turn, for a tool drawn under the trail. */
export interface TrailGroup {
  calls: ClientCallView[]
  /** No later turn of the conversation made calls of this category. */
  latest: boolean
  /** The turn is still running. */
  running: boolean
  contextFor: (call: ClientCallView) => ClientCallContext
}

export interface ClientToolRegistration {
  definition: ClientToolDefinition
  /** Runs once, on the connection that declared the tool, when the agent calls it. */
  handle(args: Record<string, unknown>, ctx: ClientCallContext): Promise<unknown> | unknown
  /**
   * Draws a call: live, on reload, in other tabs and browsers. Optional. A `trail` tool is drawn
   * once per turn for all its category's calls, which come in `group`.
   */
  render?: (call: ClientCallView, ctx: ClientCallContext, group?: TrailGroup) => ReactNode
  /** Draw only once the call's turn has ended (answered, failed or aborted). */
  renderAfterTurn?: boolean
  /** Of this tool's calls in one turn, draw only the last. */
  latestPerTurn?: boolean
  /**
   * `false` keeps a retired tool drawable (saved calls still render) without offering it to the
   * agent: it is left out of what every request declares. Default `true`.
   */
  declare?: boolean
  /** Offer the tool to this agent's conversations only. Default: every agent's. */
  offered?: (agentId: string) => boolean
  /** Draw under the activity trail of the turn rather than in the reply. */
  placement?: 'trail'
  /**
   * What remote mode calls this tool, and whether other devices may use it. Left out: the tool is
   * neither listed nor lent.
   */
  device?: { label: string; remote: boolean }
}

/** A file a call's result hands to the conversation: an upload this client made. */
export interface ClientResultFile {
  file_id: string
  /** Show an image to the agent in its next step. */
  see?: boolean
}

/** A result that carries files. A class, so a tool's own `files` field is never mistaken for it. */
export class ResultWithFiles {
  constructor(
    readonly result: unknown,
    readonly files: ClientResultFile[]
  ) {}
}

/** Answer a call with files as well as a result. */
export const withFiles = (result: unknown, files: ClientResultFile[]) => new ResultWithFiles(result, files)

const DEFAULT_CATEGORY = 'client'

const tools = new Map<string, ClientToolRegistration>()
/** Tools offered on one conversation only, by its key: an app page's tools. */
const topicTools = new Map<string, Map<string, ClientToolRegistration>>()
const categories = new Map<string, ClientCategoryDeclaration>()

const keyOf = (category: string | undefined, name: string) => `${category ?? DEFAULT_CATEGORY}/${name}`

/** Register a tool; a second one with the same `(category, name)` replaces the first. */
export function registerClientTool(registration: ClientToolRegistration): () => void {
  const key = keyOf(registration.definition.category, registration.definition.name)
  tools.set(key, registration)
  return () => {
    if (tools.get(key) === registration) tools.delete(key)
  }
}

/** Offer tools on one conversation (`topicKey`) and nowhere else. */
export function registerTopicClientTools(topic: string, registrations: ClientToolRegistration[]): () => void {
  const held = new Map(registrations.map((r) => [keyOf(r.definition.category, r.definition.name), r]))
  topicTools.set(topic, held)
  return () => {
    if (topicTools.get(topic) === held) topicTools.delete(topic)
  }
}

export function registerClientCategory(category: ClientCategoryDeclaration): () => void {
  categories.set(category.name, category)
  return () => {
    if (categories.get(category.name) === category) categories.delete(category.name)
  }
}

/**
 * What a request of a conversation declares: the registered tools, that conversation's own, and
 * the categories they use.
 */
export function declaredClientTools(topic?: string): {
  client_tools: ClientToolDeclaration[]
  client_categories: ClientCategoryDeclaration[]
} {
  const own = topic ? topicTools.get(topic) : undefined
  // A topic key is `agentId/topicId`.
  const agentId = topic?.split('/')[0] ?? ''
  return declarations([...tools.values(), ...(own?.values() ?? [])].filter((r) => isOffered(r, agentId)))
}

const isOffered = (registration: ClientToolRegistration, agentId: string) =>
  registration.declare !== false && (registration.offered?.(agentId) ?? true)

function declarations(registrations: ClientToolRegistration[]) {
  const declared = registrations.map((registration) => registration.definition)
  const used = new Set(declared.map((tool) => tool.category ?? DEFAULT_CATEGORY))
  return {
    client_tools: declared,
    client_categories: [...categories.values()].filter((category) => used.has(category.name)),
  }
}

/** The kinds of tool this device offers an agent, for the remote mode panel: each label once. */
export function deviceTools(agentId: string, topic?: string): { label: string; remote: boolean }[] {
  const seen = new Map<string, boolean>()
  for (const registration of [...tools.values(), ...(topicTools.get(topic ?? '')?.values() ?? [])]) {
    if (!registration.device || !isOffered(registration, agentId)) continue
    const { label, remote } = registration.device
    seen.set(label, remote || (seen.get(label) ?? false))
  }
  return [...seen].map(([label, remote]) => ({ label, remote }))
}

/** What remote mode lends to the person's other devices: only tools marked for it. */
export function remoteTools(agentId: string, topic?: string) {
  const lent = [...tools.values(), ...(topicTools.get(topic ?? '')?.values() ?? [])].filter((r) => r.device?.remote === true && isOffered(r, agentId))
  return { ...declarations(lent), lends: [...new Set(lent.map((r) => r.device!.label))] }
}

/** The registration for a call, by the client's own names; a conversation's own come first. */
export function findClientTool(category: string, tool: string, topic?: string): ClientToolRegistration | undefined {
  const key = keyOf(category, tool)
  return (topic ? topicTools.get(topic)?.get(key) : undefined) ?? tools.get(key)
}

/** Run a live call's `handle`, as the `client_tool_result` payload to send back. */
export async function handleClientCall(
  frame: ClientToolCallFrame['client_tool_call'],
  ctx: ClientCallContext
): Promise<{ ok: unknown; files?: ClientResultFile[] } | { error: string }> {
  const registration = findClientTool(frame.category, frame.tool, `${ctx.agentId}/${ctx.topicId}`)
  if (!registration) return { error: `this client does not provide ${frame.tool}` }
  try {
    const result = await registration.handle(frame.arguments ?? {}, ctx)
    const [value, files] = result instanceof ResultWithFiles ? [result.result, result.files] : [result, []]
    // `undefined` is not JSON; a handle with nothing to say answers `null`.
    const ok = value === undefined ? null : value
    return files.length ? { ok, files } : { ok }
  } catch (err) {
    return { error: err instanceof Error ? err.message : String(err) }
  }
}

/**
 * The calls of one turn to draw, by their tools' display options: a
 * `renderAfterTurn` tool's calls are left out while the turn is `running`, and of a
 * `latestPerTurn` tool's calls only the last is kept.
 */
export function visibleClientCalls(calls: ClientCallView[], running: boolean): ClientCallView[] {
  const shown = calls.filter((call) => !(running && findClientTool(call.category, call.tool)?.renderAfterTurn))
  return shown.filter(
    (call, at) =>
      !findClientTool(call.category, call.tool)?.latestPerTurn ||
      !shown.slice(at + 1).some((later) => later.category === call.category && later.tool === call.tool)
  )
}
