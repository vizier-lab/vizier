import { useRef, useState, type HTMLAttributes, type ReactNode } from "react";
import { motion } from "motion/react";
import { Icon } from "../../icons/Icon";
import type { Look } from "../../lib/face";
import { cx } from "../../lib/cx";
import { useDismiss } from "../../lib/dismiss";
import { Presence } from "../../lib/Motion";
import { motionDurations, motionEases } from "../../tokens/tokens";
import { AccountBadge, AccountRow, type AccountKind, type AccountProblem } from "../AccountMark/AccountMark";
import { Avatar } from "../Avatar/Avatar";
import { Badge } from "../Badge/Badge";
import { Floating } from "../Floating/Floating";
import { Menu, MenuDivider } from "../Menu/Menu";
import { MenuItem } from "../MenuItem/MenuItem";

/** One account the menu can switch to. */
export type UserMenuAccount = {
  id: string;
  kind: AccountKind;
  label: string;
  /** `user@host` for a server; This computer says where it runs. */
  sub?: string;
  problem?: AccountProblem;
};

/** The accounts part of the menu, in the desktop app. */
export type UserMenuAccounts = {
  list: UserMenuAccount[];
  active: string;
  onSwitch: (id: string) => void;
  /** Shown as a dashed row when This computer was never set up. */
  onSetUpLocal?: () => void;
  onAdd: () => void;
  onManage: () => void;
};

export type UserMenuProps = {
  /** What they are called. */
  name: string;
  /** Shown as "@danu" under the name when it differs. */
  username?: string;
  /** Their account: draws their face, and shows their card from the rail. */
  userId?: string;
  /** The face they saved. */
  look?: Look | null;
  /** Their role, shown as a rank badge: "superadmin", "owner". */
  role?: ReactNode;
  avatarSrc?: string;
  /** The 64px rail: the avatar alone, which opens a menu with who is signed in and Sign out. */
  collapsed?: boolean;
  /** Opens the profile, from the full-width row and the rail's menu. */
  onOpenProfile?: () => void;
  /** Opens the avatar editor, from the rail's menu. */
  onChangeAvatar?: () => void;
  /** Omit it where nobody signs out, such as the desktop app. */
  onSignOut?: () => void;
  /** "Sign out of team"; plain "Sign out" by default. */
  signOutLabel?: string;
  /** The desktop app's accounts: listed in the menu, and the active server badged on the avatar. */
  accounts?: UserMenuAccounts;
} & HTMLAttributes<HTMLDivElement>;

/** The account rows and actions, shared by the rail's menu and the phone drawer. */
export function AccountsMenuSection({ accounts, roomy, onDone }: { accounts: UserMenuAccounts; roomy?: boolean; onDone?: () => void }) {
  const done = (f: () => void) => () => {
    onDone?.();
    f();
  };
  return (
    <>
      <div className="px-8 pt-6 pb-2 type-mono-xs-medium tracking-wide text-faint uppercase">Accounts</div>
      {accounts.list.map((a) => (
        <AccountRow
          key={a.id}
          kind={a.kind}
          label={a.label}
          sub={a.kind === "local" ? (a.sub ?? "Runs on this machine") : a.sub}
          monoSub={a.kind === "server"}
          active={a.id === accounts.active}
          problem={a.problem}
          roomy={roomy}
          onClick={done(() => accounts.onSwitch(a.id))}
        />
      ))}
      {accounts.onSetUpLocal && (
        <AccountRow kind="local" label="Set up This computer" sub="Run Vizier on this machine too" dashed roomy={roomy} onClick={done(accounts.onSetUpLocal)} />
      )}
      <MenuDivider />
      <MenuItem icon="plus" label="Add an account…" selected={false} className={roomy ? "h-44" : undefined} onClick={done(accounts.onAdd)} />
      <MenuItem icon="sliders" label="Manage accounts" selected={false} className={roomy ? "h-44" : undefined} onClick={done(accounts.onManage)} />
    </>
  );
}

/** The signed-in person at the foot of the sidebar or rail, with sign out. */
export function UserMenu({ name, username, userId, look, role, avatarSrc, collapsed, onOpenProfile, onChangeAvatar, onSignOut, signOutLabel, accounts, className, ...rest }: UserMenuProps) {
  if (collapsed)
    return (
      <RailUser
        {...{ name, username, userId, look, role, avatarSrc, onOpenProfile, onChangeAvatar, onSignOut, signOutLabel, accounts, className }}
        {...rest}
      />
    );
  return (
    <div className={cx("flex items-center gap-10 border-t border-border py-10 pr-6 pl-10", className)} {...rest}>
      <button
        type="button"
        onClick={onOpenProfile}
        className="flex min-w-0 flex-1 items-center gap-10 rounded-md text-left transition-opacity hover:opacity-80"
      >
        <span className="relative flex">
          <Avatar name={name} userId={userId} look={look} src={avatarSrc} size="sm" square />
          {activeServer(accounts) && <AccountBadge label={activeServer(accounts)!.label} />}
        </span>
        <span className="flex min-w-0 flex-col items-start gap-2">
          <span className="truncate type-ui-medium text-fg">{name}</span>
          {role && <Badge tone="rank">{role}</Badge>}
        </span>
      </button>
      {onSignOut && (
        <button
          type="button"
          aria-label={signOutLabel ?? "Sign out"}
          onClick={onSignOut}
          className="flex size-28 shrink-0 items-center justify-center rounded-sm text-faint transition-colors hover:bg-raised hover:text-fg"
        >
          <Icon name="logout" size={16} />
        </button>
      )}
    </div>
  );
}

const activeServer = (accounts?: UserMenuAccounts) => {
  const a = accounts?.list.find((x) => x.id === accounts.active);
  return a?.kind === "server" ? a : undefined;
};

/** The rail's avatar: it opens a small menu to its right, so Sign out is never one stray click away. */
function RailUser({ name, username, userId, look, role, avatarSrc, onOpenProfile, onChangeAvatar, onSignOut, signOutLabel, accounts, className, ...rest }: Omit<UserMenuProps, "collapsed">) {
  const [open, setOpen] = useState(false);
  const anchor = useRef<HTMLDivElement>(null);
  const panel = useRef<HTMLDivElement>(null);
  useDismiss(open, () => setOpen(false), panel, anchor);
  const then = (f: () => void) => () => {
    setOpen(false);
    f();
  };
  return (
    <div ref={anchor} className={cx("flex w-full justify-center", className)} {...rest}>
      {/* As tall as the sidebar's last row, so the avatar sits level with Usage beside it. */}
      <span className="flex h-31 items-center">
        <button
          type="button"
          data-person={userId}
          // The menu says who it is, in the same place.
          data-no-portrait={open || undefined}
          aria-label={activeServer(accounts) ? `${name}, ${activeServer(accounts)!.label}` : name}
          aria-haspopup="menu"
          aria-expanded={open}
          onClick={() => setOpen((v) => !v)}
          className={cx("relative flex rounded-md transition-opacity hover:opacity-80", open && "ring-2 ring-border-hover ring-offset-2 ring-offset-shell")}
        >
          <Avatar name={name} userId={userId} look={look} src={avatarSrc} size="sm" square />
          {activeServer(accounts) && <AccountBadge label={activeServer(accounts)!.label} />}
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
              <Menu aria-label={accounts ? "Accounts" : "Account"} className={accounts ? "w-280" : "w-240"}>
                <div data-no-portrait className="flex items-center gap-10 pt-4 pr-4 pb-6 pl-8">
                  <Avatar name={name} userId={userId} look={look} src={avatarSrc} size="sm" square />
                  <span className="flex min-w-0 flex-1 flex-col items-start gap-2">
                    <span className="max-w-full truncate type-ui-strong text-fg">{name}</span>
                    {username && username !== name && <span className="max-w-full truncate type-mono-xs text-muted">@{username}</span>}
                    {role && <Badge tone="rank">{role}</Badge>}
                  </span>
                  {accounts && (
                    <button
                      type="button"
                      aria-label="Close"
                      onClick={() => setOpen(false)}
                      className="flex size-24 shrink-0 items-center justify-center rounded-sm text-faint transition-colors hover:bg-raised hover:text-fg"
                    >
                      <Icon name="close" size={14} />
                    </button>
                  )}
                </div>
                {(onOpenProfile || onChangeAvatar) && <MenuDivider />}
                {onOpenProfile && <MenuItem icon="user" label="Your profile" selected={false} onClick={then(onOpenProfile)} />}
                {onChangeAvatar && <MenuItem icon="smile" label="Change your avatar" selected={false} onClick={then(onChangeAvatar)} />}
                {accounts && (
                  <>
                    <MenuDivider />
                    <AccountsMenuSection accounts={accounts} onDone={() => setOpen(false)} />
                  </>
                )}
                {onSignOut && (
                  <>
                    <MenuDivider />
                    <MenuItem
                      icon="logout"
                      label={signOutLabel ?? "Sign out"}
                      selected={false}
                      onClick={then(onSignOut)}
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
