import { createStore } from "solid-js/store";

import {
  configSet,
  dialogOpenDirectory,
  emptySnapshot,
  ipcMessage,
  lanesCancelAll,
  lanesStopDaemons,
  queueCancel,
  queueEnqueue,
  queueLogs,
  queueMove,
  queuePreviewTasks,
  queueScanTasks,
  queueSetArgs,
  queueSnapshot,
  setupApply,
  setupTeardown,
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
  enqueue: (req: EnqueueRequest, ok?: string) => run(() => queueEnqueue(req), ok),
  cancel: (id: string, ok?: string) => run(() => queueCancel(id), ok),
  move: (id: string, delta: number, ok?: string) => run(() => queueMove(id, delta), ok),
  setArgs: (id: string, gradleArgs: string, ok?: string) =>
    run(() => queueSetArgs(id, gradleArgs), ok),
  logs: (id: string, tailLines?: number) => queueLogs(id, tailLines),
  previewTasks: (projectDir: string) => queuePreviewTasks(projectDir),
  scanTasks: (projectDir: string) => queueScanTasks(projectDir),
  cancelAll: (ok?: string) => run(lanesCancelAll, ok),
  stopLaneDaemons: (laneId?: number, ok?: string) => run(() => lanesStopDaemons(laneId), ok),
  applySetup: (ok?: string) => run(setupApply, ok),
  teardownSetup: (ok?: string) => run(setupTeardown, ok),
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
    enqueue: queueStore.enqueue,
    cancel: queueStore.cancel,
    move: queueStore.move,
    setArgs: queueStore.setArgs,
    logs: queueStore.logs,
    previewTasks: queueStore.previewTasks,
    scanTasks: queueStore.scanTasks,
    cancelAll: queueStore.cancelAll,
    stopLaneDaemons: queueStore.stopLaneDaemons,
    applySetup: queueStore.applySetup,
    teardownSetup: queueStore.teardownSetup,
    openPath: queueStore.openPath,
    pickDirectory: queueStore.pickDirectory,
  };
}
