import { createStore } from "solid-js/store";

import {
  configSet,
  dialogOpenDirectory,
  emptySnapshot,
  hookInstall,
  hookUninstall,
  ipcMessage,
  queueCancel,
  queueEnqueue,
  queueMove,
  queuePreviewTasks,
  queueScanTasks,
  queueSetArgs,
  queueSnapshot,
  slotsStopAll,
  slotsStopPid,
  systemOpenPath,
  type AppSnapshot,
  type EnqueueRequest,
  type QueueConfig,
  type QueueSession,
} from "@yohu/api";

export const SNAPSHOT_POLL_MS = 1000;

interface QueueState {
  snapshot: AppSnapshot;
  status: string;
  loading: boolean;
}

const [state, setState] = createStore<QueueState>({
  snapshot: emptySnapshot(),
  status: "",
  loading: false,
});

function applySnapshot(snapshot: AppSnapshot, status?: string): void {
  setState("snapshot", snapshot);
  if (status !== undefined) setState("status", status);
}

async function run(op: () => Promise<AppSnapshot>, ok?: string): Promise<void> {
  setState("loading", true);
  try {
    applySnapshot(await op(), ok ?? "");
  } catch (error) {
    setState("status", ipcMessage(error));
    throw error;
  } finally {
    setState("loading", false);
  }
}

export const queueStore = {
  get state() {
    return state;
  },
  setStatus: (status: string) => setState("status", status),
  refresh: () => run(queueSnapshot),
  saveConfig: (patch: Partial<QueueConfig>, ok?: string) => run(() => configSet(patch), ok),
  installHook: (ok?: string) => run(hookInstall, ok),
  uninstallHook: (ok?: string) => run(hookUninstall, ok),
  enqueue: (req: EnqueueRequest, ok?: string) => run(() => queueEnqueue(req), ok),
  cancel: (id: string, ok?: string) => run(() => queueCancel(id), ok),
  move: (id: string, delta: number, ok?: string) => run(() => queueMove(id, delta), ok),
  setArgs: (id: string, gradleArgs: string, ok?: string) =>
    run(() => queueSetArgs(id, gradleArgs), ok),
  previewTasks: (projectDir: string) => queuePreviewTasks(projectDir),
  scanTasks: (projectDir: string) => queueScanTasks(projectDir),
  stopPid: (pid: number, ok?: string) => run(() => slotsStopPid(pid), ok),
  stopAll: (ok?: string) => run(slotsStopAll, ok),
  openPath: (path: string) => systemOpenPath(path),
  pickDirectory: (title: string) => dialogOpenDirectory({ title }),
};

export function sessionFromStore(): QueueSession {
  return {
    snapshot: queueStore.state.snapshot,
    status: queueStore.state.status,
    loading: queueStore.state.loading,
    refresh: () => queueStore.refresh(),
    saveConfig: queueStore.saveConfig,
    installHook: queueStore.installHook,
    uninstallHook: queueStore.uninstallHook,
    enqueue: queueStore.enqueue,
    cancel: queueStore.cancel,
    move: queueStore.move,
    setArgs: queueStore.setArgs,
    previewTasks: queueStore.previewTasks,
    scanTasks: queueStore.scanTasks,
    stopPid: queueStore.stopPid,
    stopAll: queueStore.stopAll,
    openPath: queueStore.openPath,
    pickDirectory: queueStore.pickDirectory,
  };
}
