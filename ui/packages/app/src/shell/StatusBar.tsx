import { Component, Show } from "solid-js";

import { t } from "@yohu/api";
import { YoBadge, YoStatusBar } from "@yohu/ui";

import { queueStore } from "../stores/queue-store";

export const StatusBar: Component = () => {
  const snap = () => queueStore.state.snapshot;
  const locale = () => snap().config.locale;
  const busy = () => snap().slots.filter((s) => s.busy).length;
  const versionLabel = () => {
    const name = t(locale(), "app_name");
    const ver = snap().identity.version;
    return ver ? `${name} v${ver}` : name;
  };

  return (
    <YoStatusBar
      left={<span class="yohu-status__version">{versionLabel()}</span>}
      right={
        <span class="yohu-status__right">
          <span class="yohu-status__device">
            {t(locale(), "slots_busy")}: {busy()} / {snap().config.maxParallel}
          </span>
          <YoBadge
            text={snap().config.defaultMode === "Serial" ? t(locale(), "serial") : t(locale(), "parallel")}
            tone={snap().config.defaultMode === "Serial" ? "accent" : "warn"}
          />
          <Show when={snap().hookInstalled}>
            <YoBadge text={t(locale(), "hook_badge")} tone="success" />
          </Show>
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
