import { Component, Show } from "solid-js";

import { t } from "@yohu/api";
import { YoBadge, YoStatusBar } from "@yohu/ui";

import { queueStore } from "../stores/queue-store";

export const StatusBar: Component = () => {
  const snap = () => queueStore.state.snapshot;
  const locale = () => snap().config.locale;
  const busy = () => snap().lanes.filter((l) => l.busy).length;
  const versionLabel = () => {
    const name = t(locale(), "app_name");
    const ver = snap().identity.version;
    return ver ? `${name} v${ver}` : name;
  };
  const freeRamGb = () => {
    const mb = snap().resources.availRamMb;
    return mb > 0 ? `${(mb / 1024).toFixed(1)} GB` : "—";
  };

  return (
    <YoStatusBar
      left={<span class="yohu-status__version">{versionLabel()}</span>}
      right={
        <span class="yohu-status__right">
          <span class="yohu-status__device">
            {t(locale(), "slots_busy")}: {busy()} / {snap().effectiveMaxLanes}
          </span>
          <YoBadge
            text={`W ${snap().usedWeight}/${snap().config.weightBudget}`}
            tone={snap().usedWeight > 0 ? "warn" : "accent"}
          />
          <YoBadge
            text={`RAM ${freeRamGb()}`}
            tone={
              snap().resources.availRamMb > 0 &&
              snap().resources.availRamMb < snap().config.minFreeRamMb
                ? "error"
                : "success"
            }
          />
          <Show when={queueStore.state.status}>
            <span class="yohu-status__task" title={queueStore.state.status}>
              {queueStore.state.status}
            </span>
          </Show>
        </span>
      }
    />
  );
};
