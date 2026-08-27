/**
 * 槽位占用：内核锁快照 + 进程树清理。
 * 副作用走注入的 QueueSession。
 */

import { Component } from "solid-js";

import {
  ipcMessage,
  shortenProjectPath,
  t,
  type QueueSession,
  type SlotView,
} from "@yohu/api";
import {
  YoBadge,
  YoButton,
  YoChrome,
  YoColHeader,
  YoIconButton,
  YoPage,
  YoPanel,
  YoToaster,
  YoVirtualList,
  createToaster,
} from "@yohu/ui";

import "./slots.css";

const toaster = createToaster();
const ROW_HEIGHT = 36;

export const SlotsView: Component<{ session: QueueSession }> = (props) => {
  const locale = () => props.session.snapshot.config.locale;
  const slots = () => props.session.snapshot.slots;
  const busy = () => slots().filter((row) => row.busy).length;

  const notify = async (op: () => Promise<void>, ok?: string): Promise<void> => {
    try {
      await op();
      if (ok) toaster.show(ok, "success");
    } catch (error) {
      toaster.show(ipcMessage(error), "error");
    }
  };

  const renderRow = (row: SlotView) => {
    const pidText = row.pid
      ? row.exeName
        ? `${row.pid}  ${row.exeName}`
        : String(row.pid)
      : "—";
    const pidTitle =
      row.descendantCount > 0
        ? `pid=${row.pid}  ${row.descendantCount} ${t(locale(), "children")}`
        : `pid=${row.pid ?? ""}`;
    return (
      <div class="yohu-slots__cols">
        <span class="yohu-slots__cell yohu-slots__cell--mono">{row.index}</span>
        <span class="yohu-slots__cell">
          <YoBadge
            text={row.busy ? t(locale(), "busy") : t(locale(), "free")}
            tone={row.busy ? "warn" : "success"}
          />
        </span>
        <span class="yohu-slots__cell yohu-slots__cell--mono" title={pidTitle}>
          {pidText}
        </span>
        <span class="yohu-slots__cell">{row.mode || "—"}</span>
        <span class="yohu-slots__cell" title={row.projectDir}>
          {row.busy ? shortenProjectPath(row.projectDir) : "—"}
        </span>
        <span class="yohu-slots__cell yohu-slots__cell--mono" title={row.currentTask}>
          {row.busy ? row.currentTask || "—" : "—"}
        </span>
        <span class="yohu-slots__cell">
          <YoButton
            size="sm"
            variant="danger"
            disabled={!row.busy || !row.pid}
            onClick={() => {
              if (row.pid) void notify(() => props.session.stopPid(row.pid!), t(locale(), "cleaned"));
            }}
          >
            {t(locale(), "cleanup")}
          </YoButton>
        </span>
      </div>
    );
  };

  return (
    <YoPage class="yohu-slots">
      <YoChrome
        title={t(locale(), "slots_title")}
        leading={
          <YoBadge
            text={`${t(locale(), "slots_busy")}  ${busy()} / ${props.session.snapshot.config.maxParallel}`}
            tone={busy() > 0 ? "warn" : "success"}
          />
        }
      >
        <YoButton
          variant="danger"
          disabled={busy() === 0}
          onClick={() => void notify(() => props.session.stopAll(), t(locale(), "cleaned"))}
        >
          {t(locale(), "cleanup_all")}
        </YoButton>
        <YoIconButton
          icon="refresh"
          title={t(locale(), "refresh")}
          loading={props.session.loading}
          onClick={() => void props.session.refresh()}
        />
      </YoChrome>

      <p class="yohu-slots__hint">{t(locale(), "slots_hint")}</p>

      <YoPanel variant="pane" class="yohu-slots__list">
        <div class="yohu-slots__cols yohu-slots__cols--head" role="row">
          <YoColHeader>{t(locale(), "col_slot")}</YoColHeader>
          <YoColHeader>{t(locale(), "col_state")}</YoColHeader>
          <YoColHeader>{t(locale(), "col_pid")}</YoColHeader>
          <YoColHeader>{t(locale(), "col_mode")}</YoColHeader>
          <YoColHeader>{t(locale(), "col_project")}</YoColHeader>
          <YoColHeader>{t(locale(), "col_task")}</YoColHeader>
          <YoColHeader>{t(locale(), "col_action")}</YoColHeader>
        </div>
        <div class="yohu-slots__list-body">
          <YoVirtualList
            items={slots}
            itemHeight={ROW_HEIGHT}
            getItemKey={(row) => row.index}
            renderRow={renderRow}
            ariaLabel={t(locale(), "slots_title")}
          />
        </div>
      </YoPanel>
      <YoToaster toaster={toaster} />
    </YoPage>
  );
};
