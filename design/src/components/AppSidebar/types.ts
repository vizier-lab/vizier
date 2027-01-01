import type { IconName } from "../../icons/map";

/** One row of an app's sidebar. `fact` is quiet; `due` is a count that needs attention. */
export type AppSidebarRow = { id: string; label: string; icon?: IconName; fact?: string | number; due?: number };

export type AppSidebarOption = { value: string; label: string };

export type AppSidebarFilter =
  | { id: string; label: string; type: "switch"; value: boolean }
  | { id: string; label: string; type: "select"; value: string; options: AppSidebarOption[] };

/** What an app says its sidebar holds. Plain words, icon names, numbers and states only. */
export type AppSidebarDescription = {
  context?: { id: string; label: string; value: string; options: AppSidebarOption[] };
  search?: { placeholder: string; value?: string };
  action?: AppSidebarRow;
  rows?: AppSidebarRow[];
  groups?: { id: string; label: string; add?: { id: string; label: string }; rows: AppSidebarRow[] }[];
  filters?: AppSidebarFilter[];
  foot?: AppSidebarRow[];
  status?: string;
  /** The current row's id. */
  current?: string;
};

/** One use of the sidebar, told to the app's page. */
export type AppSidebarEvent =
  | { type: "select"; id: string }
  | { type: "add"; id: string }
  | { type: "search"; value: string }
  | { type: "context"; id: string; value: string }
  | { type: "filter"; id: string; value: boolean | string };
