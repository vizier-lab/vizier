// The desktop app's browser switch for an agent, and what its browser is signed in to.

import { Button, Card, Dialog, SwitchRow } from '@vizier/design'
import { useState } from 'react'
import { transport } from '../../api/transport'
import { toast } from '../../stores/toasts'

type Props = {
    enabled: boolean
    onChange: (enabled: boolean) => void
    /** The saved agent whose sign-ins can be forgotten. Left out for one being created. */
    agentId?: string
}

export function BrowserSettings({ enabled, onChange, agentId }: Props) {
    const [asking, setAsking] = useState(false)
    const [forgetting, setForgetting] = useState(false)

    const forget = async () => {
        if (!agentId) return
        setForgetting(true)
        try {
            await transport.desktop?.browser.forgetSignins(agentId)
            toast.success('Sign-ins forgotten')
        } catch (e) {
            toast.error('The sign-ins were not forgotten', String(e))
        } finally {
            setForgetting(false)
            setAsking(false)
        }
    }

    return (
        <Card title="Browser" description="This app only. It is off until you switch it on.">
            <div className="flex flex-col gap-12">
                <SwitchRow
                    label="Web browser"
                    helper="Open web pages in a browser of its own while you chat here. You can watch, and take over for sign-ins."
                    checked={enabled}
                    onCheckedChange={onChange}
                />
                <p className="type-small text-faint">A site you sign in to stays signed in: any of this agent’s conversations in this app can use it.</p>
                {agentId && (
                    <div>
                        <Button size="sm" onClick={() => setAsking(true)}>
                            Forget sign-ins
                        </Button>
                    </div>
                )}
            </div>
            <Dialog
                open={asking}
                tone="danger"
                title="Forget sign-ins?"
                message="This closes the agent’s open browsers and signs it out of every site. It cannot be undone."
                confirmLabel="Forget sign-ins"
                confirmLoading={forgetting}
                onConfirm={() => void forget()}
                onCancel={() => setAsking(false)}
            />
        </Card>
    )
}
