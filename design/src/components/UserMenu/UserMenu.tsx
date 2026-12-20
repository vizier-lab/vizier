import { useRef, useState, type HTMLAttributes, type ReactNode } from "react";
import { motion } from "motion/react";
import { Icon } from "../../icons/Icon";
import { cx } from "../../lib/cx";
import { useDismiss } from "../../lib/dismiss";
import { Presence } from "../../lib/Motion";
import { motionDurations, motionEases } from "../../tokens/tokens";
import { Avatar } from "../Avatar/Avatar";
import { Badge } from "../Badge/Badge";
import { Floating } from "../Floating/Floating";
import { Menu, MenuDivider } from "../Menu/Menu";
import { MenuItem } from "../MenuItem/MenuItem";

export type UserMenuProps = {
  name: string;
  /** Their role, shown as a rank badge: "superadmin", "owner". */
  role?: ReactNode;
  avatarSrc?: string;
  /** The 64px rail: the avatar alone, which opens a menu with who is signed in and Sign out. */
  collapsed?: boolean;
  /** Opens the profile, from the full-width row. */
  onOpenProfile?: () => void;
  /** Omit it where nobody signs out, such as the desktop app. */
  onSignOut?: () => void;
} & HTMLAttributes<HTMLDivElement>;

/** The signed-in person at the foot of the sidebar or rail, with sign out. */
export function UserMenu({ name, role, avatarSrc, collapsed, onOpenProfile, onSignOut, className, ...rest }: UserMenuProps) {
  if (collapsed) return <RailUser name={name} role={role} avatarSrc={avatarSrc} onSignOut={onSignOut} className={className} {...rest} />;
  return (
    <div className={cx("flex items-center gap-10 border-t border-border py-10 pr-6 pl-10", className)} {...rest}>
      <button
        type="button"
        onClick={onOpenProfile}
        className="flex min-w-0 flex-1 items-center gap-10 rounded-md text-left transition-opacity hover:opacity-80"
      >
        <Avatar name={name} src={avatarSrc} size="sm" square />
        <span className="flex min-w-0 flex-col items-start gap-2">
          <span className="truncate type-ui-medium text-fg">{name}</span>
          {role && <Badge tone="rank">{role}</Badge>}
        </span>
      </button>
      {onSignOut && (
        <button
          type="button"
          aria-label="Sign out"
          onClick={onSignOut}
          className="flex size-28 shrink-0 items-center justify-center rounded-sm text-faint transition-colors hover:bg-raised hover:text-fg"
        >
          <Icon name="logout" size={16} />
        </button>
      )}
    </div>
  );
}

/** The rail's avatar: it opens a small menu to its right, so Sign out is never one stray click away. */
function RailUser({ name, role, avatarSrc, onSignOut, className, ...rest }: Omit<UserMenuProps, "collapsed" | "onOpenProfile">) {
  const [open, setOpen] = useState(false);
  const anchor = useRef<HTMLDivElement>(null);
  const panel = useRef<HTMLDivElement>(null);
  useDismiss(open, () => setOpen(false), panel, anchor);
  return (
    <div ref={anchor} className={cx("flex w-full justify-center", className)} {...rest}>
      {/* As tall as the sidebar's last row, so the avatar sits level with Usage beside it. */}
      <span className="flex h-31 items-center">
        <button
          type="button"
          aria-label={name}
          aria-haspopup="menu"
          aria-expanded={open}
          onClick={() => setOpen((v) => !v)}
          className={cx("flex rounded-md transition-opacity hover:opacity-80", open && "ring-2 ring-border-hover ring-offset-2 ring-offset-shell")}
        >
          <Avatar name={name} src={avatarSrc} size="sm" square />
        </button>
      </span>
      <Presence>
        {open && (
          <Floating anchor={anchor} side="right" gap={8} ref={panel}>
            <motion.div
              style={{ transformOrigin: "bottom left" }}
              initial={{ opacity: 0, scale: 0.97, x: -4 }}
              animate={{ opacity: 1, scale: 1, x: 0, transition: { duration: motionDurations.base, ease: motionEases.arrive } }}
              exit={{ opacity: 0, scale: 0.98, transition: { duration: motionDurations.fast, ease: motionEases.standard } }}
            >
              <Menu aria-label="Account" className="w-220">
                <div className="flex items-center gap-10 px-8 pt-4 pb-6">
                  <Avatar name={name} src={avatarSrc} size="sm" square />
                  <span className="flex min-w-0 flex-col items-start gap-2">
                    <span className="truncate type-ui-strong text-fg">{name}</span>
                    {role && <Badge tone="rank">{role}</Badge>}
                  </span>
                </div>
                {onSignOut && (
                  <>
                    <MenuDivider />
                    <MenuItem
                      icon="logout"
                      label="Sign out"
                      selected={false}
                      onClick={() => {
                        setOpen(false);
                        onSignOut();
                      }}
                    />
                  </>
                )}
              </Menu>
            </motion.div>
          </Floating>
        )}
      </Presence>
    </div>
  );
}
