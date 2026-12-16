import type { Task } from '../../api/endpoints/tasks'
import type { ChipState } from '../../lib/schedule'

/** A task's page; a moment that has a run on record opens that run. */
export function taskHref(agentId: string, task: Task, state?: ChipState): string {
    const base = `/${agentId}/tasks/${encodeURIComponent(task.slug)}`
    const known = state === 'answered' || state === 'running' || state === 'no-response' || state === 'interrupted'
    return known && task.last_run ? `${base}?run=${encodeURIComponent(task.last_run.run_id)}` : base
}

const STATE_WORDS: Partial<Record<ChipState, string>> = {
    answered: 'Answered',
    running: 'Running',
    'no-response': 'No answer',
    interrupted: 'Cut off',
}
/** How a moment went, or nothing for one that is still ahead. */
export const stateWords = (s: ChipState) => STATE_WORDS[s]

export const wentWrong = (s: ChipState) => s === 'no-response' || s === 'interrupted'
