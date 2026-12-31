import { Button, EmptyState, IconButton, TextField } from '@vizier/design'

type AddressBarProps = { /** The page on screen. */ url?: string; address: string; onAddress: (address: string) => void; onGo: (url: string) => void }

export function AddressBar({ url, address, onAddress, onGo }: AddressBarProps) {
    const wanted = address.trim()
    const same = !!url && wanted === url
    return (
        <form
            className="flex shrink-0 items-center gap-8 px-16 pb-8 sm:px-24"
            onSubmit={(e) => {
                e.preventDefault()
                onGo(wanted)
            }}
        >
            <div className="min-w-0 flex-1">
                <TextField mono aria-label="Address" placeholder="localhost:3000" autoComplete="off" autoCapitalize="off" spellCheck={false} value={address} onChange={(e) => onAddress(e.target.value)} />
            </div>
            <IconButton type="submit" icon={same ? 'refresh' : 'arrow-right'} aria-label={same ? 'Reload' : 'Go'} disabled={!wanted} />
        </form>
    )
}

export function NoPreview() {
    return (
        <EmptyState
            icon="globe"
            className="m-auto"
            title="No preview open"
            message="Start the project’s dev server, or ask for it in your message, then enter its address above."
        />
    )
}

export function PageProblem({ problem, onRetry }: { problem: string; onRetry: () => void }) {
    return (
        <EmptyState
            kind="error"
            className="m-auto"
            title="The page didn’t load"
            message={`${problem} Check that the project’s server is running, then try again.`}
            action={
                <Button icon="refresh" onClick={onRetry}>
                    Try again
                </Button>
            }
        />
    )
}
