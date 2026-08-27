import { ModuleId } from "@yohu/api";

import { QueueView } from "./QueueView";

export const descriptor = {
  id: ModuleId.Queue,
  titleKey: "nav_queue" as const,
  icon: "play" as const,
  Component: QueueView,
};
