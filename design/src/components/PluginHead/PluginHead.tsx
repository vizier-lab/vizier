import { useState, type HTMLAttributes, type ReactNode } from "react";
import { Icon } from "../../icons/Icon";
import { cx } from "../../lib/cx";

export type PluginIconProps = {
  /** Where its icon is. Without one, or when it can't be loaded, a package stands in. */
  src?: string;
  /** Box size in px: 24 in lists, 48 at the head of its page. */
  size?: number;
  className?: string;
};

/** A plugin's icon. It is drawn as an image, so nothing in it runs. */
export function PluginIcon({ src, size = 24, className }: PluginIconProps) {
  const [broken, setBroken] = useState<string>();
  const box = cx("shrink-0 rounded-md bg-raised", className);
  if (src && broken !== src) return <img src={src} alt="" width={size} height={size} onError={() => setBroken(src)} className={cx(box, "object-contain")} style={{ width: size, height: size }} />;
  return (
    <span aria-hidden className={cx(box, "grid place-items-center")} style={{ width: size, height: size }}>
      <Icon name="package" size={Math.round(size * 0.55)} tone="muted" />
    </span>
  );
}

export type PluginHeadProps = {
  icon?: string;
  name: string;
  version?: string;
  summary?: ReactNode;
  /** Who made it, its license and links, joined by middle dots. */
  meta?: ReactNode[];
} & Omit<HTMLAttributes<HTMLDivElement>, "children">;

/** Which plugin a page is about (X141): on its review, and on its own page. */
export function PluginHead({ icon, name, version, summary, meta = [], className, ...rest }: PluginHeadProps) {
  const known = meta.filter((m) => m != null && m !== false && m !== "");
  return (
    <div className={cx("flex items-start gap-16 pb-24", className)} {...rest}>
      <PluginIcon src={icon} size={48} className="rounded-lg" />
      <div className="flex min-w-0 flex-col gap-4">
        <h2 className="flex flex-wrap items-baseline gap-x-10 type-heading text-fg">
          <span className="wrap-anywhere">{name}</span>
          {version && <span className="type-code text-muted">{version}</span>}
        </h2>
        {summary && <p className="type-body-para text-soft wrap-anywhere">{summary}</p>}
        {known.length > 0 && (
          <p className="flex flex-wrap gap-x-6 type-small text-faint">
            {known.map((m, i) => (
              <span key={i} className="flex gap-6">
                {i > 0 && <span aria-hidden>·</span>}
                {m}
              </span>
            ))}
          </p>
        )}
      </div>
    </div>
  );
}
