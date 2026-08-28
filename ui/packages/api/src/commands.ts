import { invoke } from "@tauri-apps/api/core";

import type { AppSnapshot, EnqueueRequest, QueueConfig, TaskScan } from "./types";

export const queueSnapshot = () => invoke<AppSnapshot>("queue.snapshot");

export const queueEnqueue = (req: EnqueueRequest) =>
  invoke<AppSnapshot>("queue.enqueue", { req });

export const queueCancel = (id: string) => invoke<AppSnapshot>("queue.cancel", { id });

export const queueMove = (id: string, delta: number) =>
  invoke<AppSnapshot>("queue.move", { id, delta });

export const queueSetArgs = (id: string, gradleArgs: string) =>
  invoke<AppSnapshot>("queue.setArgs", { id, gradleArgs });

export const queuePreviewTasks = (projectDir: string) =>
  invoke<TaskScan>("queue.previewTasks", { projectDir });

export const queueScanTasks = (projectDir: string) =>
  invoke<TaskScan>("queue.scanTasks", { projectDir });

export const slotsStopPid = (pid: number) => invoke<AppSnapshot>("slots.stopPid", { pid });

export const slotsStopAll = () => invoke<AppSnapshot>("slots.stopAll");

export const hookInstall = () => invoke<AppSnapshot>("hook.install");

export const hookUninstall = () => invoke<AppSnapshot>("hook.uninstall");

/** 只提交用户改动的字段；未提供的字段以磁盘当前值为准。 */
export const configSet = (patch: Partial<QueueConfig>) =>
  invoke<AppSnapshot>("config.set", { patch });

export const systemOpenPath = (path: string) => invoke<void>("system.openPath", { path });
