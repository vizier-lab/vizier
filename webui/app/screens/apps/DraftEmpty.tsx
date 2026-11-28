/** An app with no version yet (spec 071 frame I): the chat beside it is where it starts. */
export function DraftEmpty({ driverName }: { driverName?: string }) {
    return (
        <div className="grid min-h-0 flex-1 place-items-center px-24 py-40 text-center">
            <p className="m-0 type-body text-faint">
                {driverName ? `Tell ${driverName} what to build` : 'No agent can build this app yet'}
            </p>
        </div>
    )
}
