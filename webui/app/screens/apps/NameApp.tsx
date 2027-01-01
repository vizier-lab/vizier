// A page drawn in a chat is named before it becomes an app: a name, and an icon or picture.

import { Dialog, TextField } from '@vizier/design'
import { useEffect, useRef, useState } from 'react'
import { useNavigate } from 'react-router'
import { uiPageSource, getUiPage } from '../../api/endpoints/chat'
import { base64Of, type Look } from '../../lib/apps/details'
import { useApps, type PageRef } from '../../stores/apps'
import { toast } from '../../stores/toasts'
import { AppLook } from './AppLook'

/** The server's limit on an app's name. */
const MAX_NAME = 60

/** The page as it is now: its source and saved state, read from the account that holds it. */
async function readPage({ agent_id, channel_id, topic_id, page_id, version }: PageRef) {
    const [html, page] = await Promise.all([
        uiPageSource(agent_id, topic_id, page_id, version, channel_id),
        getUiPage(agent_id, topic_id, page_id, channel_id),
    ])
    return { agent_id, html, state: page.state }
}

export function NameApp() {
    const naming = useApps((s) => s.naming)
    const nameApp = useApps((s) => s.name)
    const navigate = useNavigate()
    const [name, setName] = useState('')
    const [look, setLook] = useState<Look>({ icon: null, picture: null })
    const [saving, setSaving] = useState(false)
    const field = useRef<HTMLDivElement>(null)
    const open = !!naming
    const page = naming?.page

    // Every opening starts afresh (a page brings its title), ready to type. The dialog has opened
    // by the time this runs, and put the focus on its ×.
    useEffect(() => {
        if (!naming) return
        setName(naming.title.slice(0, MAX_NAME))
        setLook({ icon: null, picture: null })
        setSaving(false)
        field.current?.querySelector('input')?.focus()
    }, [naming])

    const close = () => nameApp(null)

    const create = () => {
        if (!name.trim() || saving) return
        setSaving(true)
        const details = {
            name: name.trim(),
            ...(look.picture ? { picture: base64Of(look.picture) } : look.icon ? { icon: look.icon } : {}),
        }
        const apps = useApps.getState()
        const made = page
            ? readPage(page)
                  .then((read) => apps.addFromPage({ ...read, ...details }))
                  .then((app) => toast.success(`${app.name} is on your rail`))
            : apps.create(details).then((app) => navigate(`/apps/${app.id}`))
        made.then(close)
            .catch((e: unknown) =>
                toast.error(page ? "Couldn't add it to your rail" : "Couldn't start a new app", e instanceof Error ? e.message : undefined)
            )
            .finally(() => setSaving(false))
    }

    return (
        <Dialog
            open={open}
            title={page ? 'Add to rail' : 'New app'}
            confirmLabel={page ? 'Add' : 'Create'}
            confirmDisabled={!name.trim()}
            confirmLoading={saving}
            onConfirm={create}
            onCancel={close}
        >
            <div ref={field}>
                <TextField
                    label="Name"
                    value={name}
                    maxLength={MAX_NAME}
                    autoComplete="off"
                    onChange={(e) => setName(e.target.value)}
                    onKeyDown={(e) => {
                        if (e.key !== 'Enter' || e.nativeEvent.isComposing) return
                        e.preventDefault()
                        create()
                    }}
                />
            </div>
            <AppLook look={look} onChange={setLook} letter={Array.from(name.trim())[0] ?? '?'} />
        </Dialog>
    )
}
