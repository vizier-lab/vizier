/** An app with no version yet (spec 072 frame I): the chat beside it is where it starts. */
export function DraftEmpty({ driverName, building }: { driverName?: string; building?: boolean }) {
    return (
        <div className="grid min-h-0 flex-1 place-items-center px-24 py-32 text-center">
            <p className="m-0 type-body text-faint">
                {!driverName ? 'No agent can build this app yet' : building ? `${driverName} is building the first version` : `Tell ${driverName} what to build`}
            </p>
        </div>
    )
}
