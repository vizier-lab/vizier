import type { HTMLAttributes } from "react";
import { cx } from "../../lib/cx";

export type CertificateDetailsProps = {
  /** Who the certificate names. */
  subject: string;
  /** Who vouches for it; the same as `subject` for a self-signed one. */
  issuer: string;
  selfSigned?: boolean;
  /** `YYYY-MM-DD`; shown as a date. */
  notAfter?: string;
  /** SHA-256, as hex pairs joined by `:`. */
  sha256: string;
  /** A fingerprint shown beside this one, for a certificate that changed. */
  previousSha256?: string;
} & HTMLAttributes<HTMLDListElement>;

/** The 32 pairs of a SHA-256 in four lines of eight, so two can be compared by eye. */
function fingerprintLines(sha256: string) {
  const pairs = sha256.toUpperCase().split(/[^0-9A-F]+/).filter(Boolean);
  const lines: string[] = [];
  for (let i = 0; i < pairs.length; i += 8) lines.push(pairs.slice(i, i + 8).join(":"));
  return lines;
}

function date(iso?: string) {
  if (!iso) return "";
  const d = new Date(`${iso}T00:00:00`);
  return Number.isNaN(d.getTime()) ? iso : d.toLocaleDateString(undefined, { day: "numeric", month: "short", year: "numeric" });
}

/** What a person needs to decide whether to trust a certificate: who it names, who signed it and its fingerprint. */
export function CertificateDetails({ subject, issuer, selfSigned, notAfter, sha256, previousSha256, className, ...rest }: CertificateDetailsProps) {
  const row = "contents";
  const dt = "type-small text-faint";
  const dd = "m-0 min-w-0 type-small text-fg [overflow-wrap:anywhere]";
  const fp = "m-0 type-mono-xs text-fg";
  return (
    <dl className={cx("grid grid-cols-[92px_1fr] gap-x-12 gap-y-6 rounded-lg border border-border bg-ground px-14 py-12", className)} {...rest}>
      <div className={row}>
        <dt className={dt}>Issued to</dt>
        <dd className={cx(dd, "type-mono-xs")}>{subject || "—"}</dd>
      </div>
      <div className={row}>
        <dt className={dt}>Issued by</dt>
        <dd className={dd}>{selfSigned ? "Itself (self-signed)" : issuer || "—"}</dd>
      </div>
      {notAfter && (
        <div className={row}>
          <dt className={dt}>Valid until</dt>
          <dd className={dd}>{date(notAfter)}</dd>
        </div>
      )}
      {previousSha256 && (
        <div className={row}>
          <dt className={dt}>Trusted before</dt>
          <dd className={fp}>
            {fingerprintLines(previousSha256).map((l) => (
              <span key={l} className="block text-muted">{l}</span>
            ))}
          </dd>
        </div>
      )}
      <div className={row}>
        <dt className={dt}>{previousSha256 ? "Shown now" : "SHA-256"}</dt>
        <dd className={fp}>
          {fingerprintLines(sha256).map((l) => (
            <span key={l} className="block">{l}</span>
          ))}
        </dd>
      </div>
    </dl>
  );
}
