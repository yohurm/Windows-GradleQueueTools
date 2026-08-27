import { ModuleId } from "@yohu/api";

import { SlotsView } from "./SlotsView";

export const descriptor = {
  id: ModuleId.Slots,
  titleKey: "nav_slots" as const,
  icon: "log" as const,
  Component: SlotsView,
};
