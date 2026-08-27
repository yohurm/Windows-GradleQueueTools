export const ModuleId = {
  Queue: "queue",
  Slots: "slots",
  Settings: "settings",
} as const;

export type ModuleId = (typeof ModuleId)[keyof typeof ModuleId];

export const APP_ICON_SRC = "/app-icon.png";
