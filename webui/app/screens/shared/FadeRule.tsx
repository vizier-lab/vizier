/** A hairline that fades out at both ends, as the header rules do. */
export function FadeRule({ className = '' }: { className?: string }) {
    return <span aria-hidden className={`block h-px bg-[linear-gradient(to_right,transparent,var(--vz-border)_14%,var(--vz-border)_86%,transparent)] ${className}`} />
}
