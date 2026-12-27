// The work behind the `interface` background tools, loaded only when an agent calls one. Everything
// goes through the background store, the path the Appearance settings take, so its limits on what a
// picture may be hold for an agent too.

import { SCENES } from '@vizier/design/scenes'
import { z } from 'zod'
import { topicFiles } from '../../api/endpoints/chat'
import type { SessionFileRecord } from '../../api/frames'
import { transport } from '../../api/transport'
import { useBackground } from '../../stores/background'
import { topicKey } from '../../stores/connection'
import { channelOf, useTurns } from '../../stores/turns'
import { MIN_STRENGTH, pictureProblem } from '../background'
import type { ClientCallContext } from '../clientTools'
import { parseArgs } from './args'

const SHOWN = ['none', 'picture', ...SCENES.map((s) => s.id)] as const

const SET_INPUT = z
    .object({
        background: z.enum(SHOWN).optional(),
        file: z.string().min(1).optional(),
        show_on: z.enum(['home_and_chats', 'home']).optional(),
        look: z.enum(['photo', 'dots']).optional(),
        strength: z.number().min(MIN_STRENGTH).max(100).optional(),
        play: z.boolean().optional(),
        position: z.object({ x: z.number().min(0).max(1), y: z.number().min(0).max(1) }).strict().optional(),
    })
    .strict()

function current() {
    const { shown, picture, where, dots, strength, play, x, y, lost } = useBackground.getState()
    return {
        background: shown,
        ...(picture && { picture: { name: picture.name, width: picture.width, height: picture.height, animated: picture.moving, ...(lost && { missing: true }) } }),
        show_on: where === 'home' ? 'home' : 'home_and_chats',
        strength,
        play,
        ...(shown === 'picture' && { look: dots ? 'dots' : 'photo', position: { x, y } }),
    }
}

const newest = (files: SessionFileRecord[], name: string) =>
    files.filter((f) => f.filename === name || f.id === name || f.file_id === name).sort((a, b) => Date.parse(b.added_at) - Date.parse(a.added_at))[0]

/** A file of the conversation by its name, from what is on the page or else from the server. */
async function findFile(name: string, { agentId, topicId }: ClientCallContext): Promise<SessionFileRecord> {
    const here = newest(useTurns.getState().topics[topicKey(agentId, topicId)]?.files ?? [], name)
    if (here) return here
    const channel = channelOf(agentId, topicId)
    const size = 100
    for (let offset = 0; ; offset += size) {
        const page = await topicFiles(agentId, topicId, offset, size, channel)
        const found = newest(page.items, name)
        if (found) return found
        if (page.items.length < size) break
    }
    throw new Error(`no file named "${name}" in this conversation; save it to the conversation first, or use the exact name of a file already in it`)
}

async function useFile(name: string, ctx: ClientCallContext) {
    const record = await findFile(name, ctx)
    const about = { name: record.filename, type: record.mime_type, size: record.size }
    // Said before the download, so a video isn't fetched only to be refused.
    const problem = pictureProblem(about)
    if (problem) throw new Error(problem)
    const res = await transport.fetchFile(`/files/${record.file_id}`, { signal: ctx.signal })
    if (!res.ok) throw new Error(`"${record.filename}" couldn't be read (${res.status})`)
    const bytes = await res.blob()
    if (ctx.signal?.aborted) throw new Error('stopped')
    await useBackground.getState().use(new File([bytes], record.filename, { type: record.mime_type }))
}

export function getBackground() {
    return { current: current(), built_in: SCENES.map(({ id, name, about }) => ({ id, name, description: about })) }
}

export async function setBackground(args: Record<string, unknown>, ctx: ClientCallContext) {
    const input = parseArgs(SET_INPUT, args)
    const { background, file, show_on, look, strength, play, position } = input
    if (Object.values(input).every((v) => v === undefined)) throw new Error('give background, file or something to change about how it is shown')
    if (file !== undefined && background !== undefined && background !== 'picture') throw new Error('give background or file, not both')
    if (background === 'picture' && file === undefined && !useBackground.getState().picture)
        throw new Error('this person has no picture of their own yet; give file, the name of a picture in this conversation')
    if (file !== undefined) await useFile(file, ctx)
    useBackground.getState().set({
        ...(file === undefined && background !== undefined && { shown: background }),
        ...(show_on && { where: show_on === 'home' ? ('home' as const) : ('all' as const) }),
        ...(look && { dots: look === 'dots' }),
        ...(strength !== undefined && { strength }),
        ...(play !== undefined && { play }),
        ...position,
    })
    return { current: current() }
}
