/**
 * 执行车道：Broker 内存态车道快照 + 作业取消 / 精准车道 Daemon 清理。
 */

import { Component } from "solid-js";

import {
  ipcMessage,
  shortenProjectPath,
  t,
  type LaneView,
  type QueueSession,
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
  const lanes = () => props.session.snapshot.lanes;
  const busy = () => lanes().filter((row) => row.busy).length;

  const notify = async (op: () => Promise<void>, ok?: string): Promise<void> => {
    try {
      await op();
      if (ok) toaster.show(ok, "success");
    } catch (error) {
      toaster.show(ipcMessage(error), "error");
    }
  };

  const renderRow = (row: LaneView) => {
    const stateText = row.draining
      ? t(locale(), "draining")
      : row.busy
        ? t(locale(), "busy")
        : t(locale(), "free");
    const stateTone = row.draining ? "error" : row.busy ? "warn" : "success";

    return (
      <div class="yohu-slots__cols">
        <span class="yohu-slots__cell yohu-slots__cell--mono">{row.id}</span>
        <span class="yohu-slots__cell">
          <YoBadge text={stateText} tone={stateTone} />
        </span>
        <span class="yohu-slots__cell yohu-slots__cell--mono">
          {row.pid ?? "—"}
        </span>
        <span class="yohu-slots__cell">{row.weight ?? "—"}</span>
        <span class="yohu-slots__cell" title={row.projectDir}>
          {row.busy ? shortenProjectPath(row.projectDir) : "—"}
        </span>
        <span class="yohu-slots__cell yohu-slots__cell--mono" title={row.currentTask}>
          {row.busy ? row.currentTask || "—" : "—"}
        </span>
        <span class="yohu-slots__cell">
          {row.busy && row.jobId ? (
            <YoButton
              size="sm"
              variant="danger"
              disabled={row.draining}
              onClick={() => {
                if (row.jobId) void notify(() => props.session.cancel(row.jobId!), t(locale(), "cleaned"));
              }}
            >
              {t(locale(), "cleanup")}
            </YoButton>
          ) : (
            <YoButton
              size="sm"
              variant="ghost"
              onClick={() => void notify(() => props.session.stopLaneDaemons(row.id), t(locale(), "cleaned"))}
            >
              {t(locale(), "stop_daemon")}
            </YoButton>
          )}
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
            text={`${t(locale(), "slots_busy")}  ${busy()} / ${props.session.snapshot.effectiveMaxLanes}`}
            tone={busy() > 0 ? "warn" : "success"}
          />
        }
      >
        <YoButton
          variant="secondary"
          onClick={() => void notify(() => props.session.stopLaneDaemons(undefined), t(locale(), "cleaned"))}
        >
          {t(locale(), "stop_all_daemons")}
        </YoButton>
        <YoButton
          variant="danger"
          disabled={busy() === 0}
          onClick={() => void notify(() => props.session.cancelAll(), t(locale(), "cleaned"))}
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
            items={lanes}
            itemHeight={ROW_HEIGHT}
            getItemKey={(row) => row.id}
            renderRow={renderRow}
            ariaLabel={t(locale(), "slots_title")}
          />
        </div>
      </YoPanel>
      <YoToaster toaster={toaster} />
    </YoPage>
  );
};
