import { useId, type HTMLAttributes, type ReactNode } from "react";
import { cx } from "../../lib/cx";

export type FileGalleryProps = {
  /** When its files changed: "Today", "This week", "November". It stays in view while they scroll. */
  title: ReactNode;
  /** FileCards with `look="gallery"`. */
  children: ReactNode;
} & Omit<HTMLAttributes<HTMLElement>, "title">;

/** One group of a gallery of files: four across on a desktop page, two on a phone. */
export function FileGallery({ title, children, className, ...rest }: FileGalleryProps) {
  const id = useId();
  return (
    <section aria-labelledby={id} className={cx("@container flex min-w-0 flex-col", className)} {...rest}>
      <h2 id={id} className="sticky top-0 z-10 -mt-10 bg-panel pt-20 pb-10 type-ui-strong text-fg">
        {title}
      </h2>
      <div className="grid grid-cols-2 gap-12 @min-[480px]:grid-cols-[repeat(auto-fill,minmax(200px,1fr))] @min-[480px]:gap-16">{children}</div>
    </section>
  );
}
