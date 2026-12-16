/**
 * 编译队列：入队表单 + 作业清单（实时接入本地 Broker）。
 * 副作用走注入的 QueueSession；本文件只持表单草稿。
 */

import { Component, Show, createEffect, createSignal, onCleanup } from "solid-js";

import {
  ipcMessage,
  shortenProjectPath,
  t,
  type JobState,
  type JobView,
  type QueueSession,
  type TaskScan,
} from "@yohu/api";
import {
  YoBadge,
  YoButton,
  YoChrome,
  YoColHeader,
  YoEmptyState,
  YoIconButton,
  YoPage,
  YoPanel,
  YoSelect,
  YoTextField,
  YoToaster,
  YoVirtualList,
  createToaster,
  openContextMenu,
} from "@yohu/ui";

import { queueRowMenu } from "./menu";
import "./queue.css";

const toaster = createToaster();
const ROW_HEIGHT = 32;
const SCAN_DEBOUNCE_MS = 400;

function stateBadge(
  state: JobState,
  locale: "zh" | "en",
): { text: string; tone: "neutral" | "accent" | "success" | "warn" | "error" } {
  switch (state) {
    case "running":
      return { text: t(locale, "running"), tone: "warn" };
    case "queued":
      return { text: t(locale, "waiting"), tone: "neutral" };
    case "draining":
      return { text: t(locale, "draining"), tone: "error" };
    case "succeeded":
      return { text: t(locale, "succeeded"), tone: "success" };
    case "failed":
      return { text: t(locale, "failed"), tone: "error" };
    case "cancelled":
      return { text: t(locale, "cancelled"), tone: "neutral" };
    case "stalled":
      return { text: t(locale, "stalled"), tone: "error" };
    case "timedOut":
      return { text: t(locale, "timed_out"), tone: "error" };
  }
}

export const QueueView: Component<{ session: QueueSession }> = (props) => {
  const locale = () => props.session.snapshot.config.locale;
  const jobs = () => props.session.snapshot.jobs;
  const [project, setProject] = createSignal("");
  const [task, setTask] = createSignal("");
  const [extra, setExtra] = createSignal("");
  const [selectedId, setSelectedId] = createSignal<string | null>(null);
  const [editArgs, setEditArgs] = createSignal("");
  const [scan, setScan] = createSignal<TaskScan | null>(null);
  let scanToken = 0;

  const selected = () => jobs().find((job) => job.id === selectedId()) ?? null;

  createEffect((prev?: string | null) => {
    const id = selectedId();
    if (id !== prev) {
      setEditArgs(jobs().find((job) => job.id === id)?.gradleArgs ?? "");
    }
    return id;
  });

  const runScan = (dir: string): void => {
    const trimmed = dir.trim();
    if (!trimmed) {
      setScan(null);
      setTask("");
      return;
    }
    const token = ++scanToken;
    void props.session.previewTasks(trimmed).then((preview) => {
      if (token !== scanToken) return;
      setScan(preview);
      if (preview.tasks.length > 0 && (!task() || !preview.tasks.includes(task()))) {
        setTask(preview.tasks[0] ?? "");
      }
      if (!preview.hasWrapper) return;
      void props.session.scanTasks(trimmed).then((remote) => {
        if (token !== scanToken) return;
        setScan(remote);
        if (remote.tasks.length > 0 && (!task() || !remote.tasks.includes(task()))) {
          setTask(remote.tasks[0] ?? "");
        }
      });
    });
  };

  createEffect(() => {
    const dir = project();
    const handle = window.setTimeout(() => runScan(dir), SCAN_DEBOUNCE_MS);
    onCleanup(() => window.clearTimeout(handle));
  });

  const scanMessage = (): { text: string; error: boolean } | null => {
    const current = scan();
    if (!current) return null;
    if (current.pending) return { text: t(locale(), "scanning"), error: false };
    if (current.error === "gradlew") return { text: t(locale(), "no_gradlew"), error: true };
    if (current.error === "empty") return { text: t(locale(), "no_tasks"), error: true };
    if (current.error) return { text: `${t(locale(), "scan_failed")}  ${current.error}`, error: true };
    return null;
  };

  const notify = async (op: () => Promise<void>, ok?: string): Promise<void> => {
    try {
      await op();
      if (ok) toaster.show(ok, "success");
    } catch (error) {
      toaster.show(ipcMessage(error), "error");
    }
  };

  const renderRow = (job: JobView, index: number) => {
    const badge = stateBadge(job.state, locale());
    const coalesced = job.coalescedCount > 1 ? ` ×${job.coalescedCount}` : "";
    return (
      <div class="yohu-queue__cols">
        <span class="yohu-queue__cell yohu-queue__cell--mono">{index + 1}</span>
        <span class="yohu-queue__cell">
          <YoBadge text={`${badge.text}${coalesced}`} tone={badge.tone} />
        </span>
        <span class="yohu-queue__cell" title={job.projectDir}>
          {shortenProjectPath(job.projectDir)}
        </span>
        <span class="yohu-queue__cell yohu-queue__cell--mono" title={job.currentTask || job.gradleArgs}>
          {job.currentTask || job.gradleArgs || "—"}
        </span>
        <span class="yohu-queue__cell yohu-queue__cell--mono">
          {job.gradleArgs ? `${job.gradleArgs} [${job.weight}]` : "—"}
        </span>
        <span class="yohu-queue__cell yohu-queue__cell--mono">
          {job.pid ?? (job.exitCode !== null ? `exit ${job.exitCode}` : "—")}
        </span>
      </div>
    );
  };

  return (
    <YoPage class="yohu-queue">
      <YoChrome title={t(locale(), "queue_title")}>
        <YoIconButton
          icon="refresh"
          title={t(locale(), "refresh")}
          loading={props.session.loading}
          onClick={() => void props.session.refresh()}
        />
      </YoChrome>

      <YoPanel title={t(locale(), "enqueue")}>
        <div class="yohu-queue__form">
          <div class="yohu-queue__project">
            <YoTextField
              label={t(locale(), "project_dir")}
              value={project()}
              onInput={setProject}
              placeholder={t(locale(), "project_dir_ph")}
            />
          </div>
          <YoButton
            variant="secondary"
            onClick={() =>
              void props.session.pickDirectory(t(locale(), "project_dir")).then((dir) => {
                if (dir) setProject(dir);
              })
            }
          >
            {t(locale(), "browse")}
          </YoButton>
          <div class="yohu-queue__form-tasks">
            <div class="yohu-queue__task">
              <YoSelect
                block
                disabled={!scan()?.tasks.length}
                placeholder={scan()?.pending ? t(locale(), "scanning") : t(locale(), "pick_task")}
                value={task()}
                options={(scan()?.tasks ?? []).map((name) => ({ value: name, label: name }))}
                onChange={setTask}
              />
            </div>
            <div class="yohu-queue__args">
              <YoTextField
                label={t(locale(), "extra_args")}
                value={extra()}
                onInput={setExtra}
                placeholder={t(locale(), "extra_args_ph")}
              />
            </div>
            <YoButton
              disabled={!task().trim()}
              onClick={() =>
                void notify(
                  () =>
                    props.session.enqueue(
                      {
                        projectDir: project().trim(),
                        task: task().trim(),
                        extraArgs: extra().trim(),
                      },
                      t(locale(), "added"),
                    ),
                  t(locale(), "added"),
                )
              }
            >
              {t(locale(), "enqueue")}
            </YoButton>
          </div>
        </div>
        <Show when={scanMessage()}>
          {(msg) => (
            <div class="yohu-queue__hint" classList={{ "yohu-queue__hint--error": msg().error }}>
              {msg().text}
            </div>
          )}
        </Show>
      </YoPanel>

      <YoPanel variant="pane" class="yohu-queue__list" title={t(locale(), "queue_title")}>
        <Show
          when={jobs().length > 0}
          fallback={<YoEmptyState icon="play" title={t(locale(), "queue_empty")} description={t(locale(), "queue_empty_desc")} />}
        >
          <div class="yohu-queue__cols yohu-queue__cols--head" role="row">
            <YoColHeader>{t(locale(), "col_pos")}</YoColHeader>
            <YoColHeader>{t(locale(), "col_state")}</YoColHeader>
            <YoColHeader>{t(locale(), "col_project")}</YoColHeader>
            <YoColHeader>{t(locale(), "col_task")}</YoColHeader>
            <YoColHeader>{t(locale(), "col_args")}</YoColHeader>
            <YoColHeader>{t(locale(), "col_pid")}</YoColHeader>
          </div>
          <div class="yohu-queue__list-body">
            <YoVirtualList
              items={jobs}
              itemHeight={ROW_HEIGHT}
              getItemKey={(job) => job.id}
              selectedKey={selectedId}
              onSelectRow={(job) => setSelectedId(job.id)}
              onRowContextMenu={(job, _key, event) => {
                event.preventDefault();
                setSelectedId(job.id);
                openContextMenu(queueRowMenu, {
                  x: event.clientX,
                  y: event.clientY,
                  ctx: {
                    canMove: job.state === "queued",
                    labels: {
                      up: t(locale(), "move_up"),
                      down: t(locale(), "move_down"),
                      remove: t(locale(), "remove"),
                    },
                    up: () => void notify(() => props.session.move(job.id, -1)),
                    down: () => void notify(() => props.session.move(job.id, 1)),
                    remove: () =>
                      void notify(() => props.session.cancel(job.id), t(locale(), "removed")),
                  },
                });
              }}
              renderRow={renderRow}
              ariaLabel={t(locale(), "queue_title")}
            />
          </div>
        </Show>
      </YoPanel>

      <Show when={selected()}>
        {(job) => (
          <div class="yohu-queue__actions">
            <Show when={job().state === "queued"}>
              <YoButton variant="secondary" onClick={() => void notify(() => props.session.move(job().id, -1))}>
                {t(locale(), "move_up")}
              </YoButton>
              <YoButton variant="secondary" onClick={() => void notify(() => props.session.move(job().id, 1))}>
                {t(locale(), "move_down")}
              </YoButton>
              <YoTextField ariaLabel={t(locale(), "col_args")} value={editArgs()} onInput={setEditArgs} />
              <YoButton variant="secondary" onClick={() => void notify(() => props.session.setArgs(job().id, editArgs()))}>
                {t(locale(), "save_args")}
              </YoButton>
            </Show>
            <Show when={job().state === "queued" || job().state === "running"}>
              <YoButton
                variant="danger"
                onClick={() => void notify(() => props.session.cancel(job().id), t(locale(), "removed"))}
              >
                {t(locale(), "remove")}
              </YoButton>
            </Show>
            <Show when={job().logPath}>
              <YoButton variant="secondary" onClick={() => void props.session.openPath(job().logPath)}>
                {t(locale(), "open_log")}
              </YoButton>
            </Show>
          </div>
        )}
      </Show>
      <YoToaster toaster={toaster} />
    </YoPage>
  );
};
