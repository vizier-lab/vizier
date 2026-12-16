// An app nobody drives (spec 072 frame E): its page and data still work beside this, which says
// what is paused and why, and offers the driver picker.

import { Button, Composer, Icon, PageBar } from '@vizier/design'
import { useRef, useState } from 'react'
import type { AppDetail } from '../../api/endpoints/apps'
import { noDriverMessage } from '../../lib/apps/drivers'
import { NotificationsBell } from '../shared/NotificationsBell'
import { AppDrivers } from './AppDrivers'

type Props = {
    app: AppDetail
    /** A phone's bar already carries the bell. */
    bell?: boolean
}

export function NoDriver({ app, bell = true }: Props) {
    const [choosing, setChoosing] = useState(false)
    const anchor = useRef<HTMLDivElement>(null)
    return (
        <div className="flex min-h-0 flex-1 flex-col">
            <header className="shrink-0">
                <PageBar className="sm:px-16" actions={bell && <NotificationsBell />}>
                    <div className="flex min-w-0 flex-1">
                        <div ref={anchor} className="min-w-0">
                            <button
                                type="button"
                                aria-haspopup="dialog"
                                aria-expanded={choosing}
                                onClick={() => setChoosing((o) => !o)}
                                className="flex max-w-full cursor-pointer items-center gap-10 rounded-md p-6 text-left hover:bg-raised"
                            >
                                <span className="grid size-24 shrink-0 place-items-center rounded-full border border-dashed border-border-strong">
                                    <span className="size-6 rounded-full bg-retrying" />
                                </span>
                                <span className="flex min-w-0 flex-col gap-2">
                                    <span className="flex items-center gap-6">
                                        <span className="truncate type-ui-medium text-fg">No driver</span>
                                        <Icon name="chevron-down" size={14} tone="muted" />
                                    </span>
                                    <span className="truncate type-mono-xs text-faint">choose one to chat</span>
                                </span>
                            </button>
                        </div>
                    </div>
                </PageBar>
            </header>
            <div className="flex min-h-0 flex-1 flex-col items-center justify-center gap-10 overflow-y-auto px-32 text-center">
                <span aria-hidden className="size-8 shrink-0 rounded-full bg-retrying" />
                <h2 className="m-0 type-heading text-fg">{app.name} has no driver</h2>
                <p className="m-0 max-w-320 type-small text-muted">{noDriverMessage(app.former_driver, app.manifest)}</p>
                <Button variant="primary" onClick={() => setChoosing(true)}>
                    Choose a driver
                </Button>
            </div>
            <div className="shrink-0 p-16">
                <Composer
                    agentName=""
                    value=""
                    mic={false}
                    onValueChange={() => {}}
                    onSend={() => {}}
                    disabledReason="Choose a driver to chat"
                />
            </div>
            {choosing && <AppDrivers appId={app.id} appName={app.name} anchor={anchor} onClose={() => setChoosing(false)} />}
        </div>
    )
}
