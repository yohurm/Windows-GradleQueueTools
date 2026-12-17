/**
 * 设置面板：外观 / 调度与保护 / JDK 清单 / 关于。
 */

import { Component, For, Show, createEffect, createSignal } from "solid-js";

import {
  APP_ICON_SRC,
  ipcMessage,
  splitPathEnds,
  t,
  type DaemonIsolation,
  type Density,
  type GuardMode,
  type Locale,
  type QueueConfig,
  type QueueSession,
  type Theme,
} from "@yohu/api";
import {
  YoBadge,
  YoButton,
  YoChrome,
  YoPanel,
  YoSegmentedButton,
  YoSelect,
  YoSwitch,
  YoTextField,
  YoToaster,
  createToaster,
  setDensity,
  setTheme,
} from "@yohu/ui";

import "./settings.css";

const toaster = createToaster();

function EffectBadge(props: { text: string }) {
  return <YoBadge text={props.text} tone="accent" />;
}

function ItemHead(props: { label: string; effect: string }) {
  return (
    <div class="yohu-settings__item-head">
      <span class="yohu-settings__item-label">{props.label}</span>
      <EffectBadge text={props.effect} />
    </div>
  );
}

function PathOpenField(props: { path: string; openLabel: string; onOpen: () => void }) {
  const parts = () => splitPathEnds(props.path);
  return (
    <div class="yohu-settings__item-control yohu-settings__item-control--path">
      <div class="yohu-settings__path" title={props.path || undefined}>
        <span class="yohu-settings__path-head">{parts().head}</span>
        <span class="yohu-settings__path-tail">{parts().tail}</span>
      </div>
      <YoButton variant="secondary" onClick={() => void props.onOpen()}>
        {props.openLabel}
      </YoButton>
    </div>
  );
}

export const SettingsView: Component<{ session: QueueSession }> = (props) => {
  const locale = () => props.session.snapshot.config.locale;
  const cfg = () => props.session.snapshot.config;
  const snap = () => props.session.snapshot;

  const [lanesDraft, setLanesDraft] = createSignal(String(cfg().maxLanes));
  const [budgetDraft, setBudgetDraft] = createSignal(String(cfg().weightBudget));
  const [ramDraft, setRamDraft] = createSignal(String(cfg().minFreeRamMb));
  const [idleDraft, setIdleDraft] = createSignal(String(cfg().idleTimeoutSec));
  const [maxBuildDraft, setMaxBuildDraft] = createSignal(String(cfg().maxBuildMinutes));

  createEffect(() => {
    setLanesDraft(String(cfg().maxLanes));
    setBudgetDraft(String(cfg().weightBudget));
    setRamDraft(String(cfg().minFreeRamMb));
    setIdleDraft(String(cfg().idleTimeoutSec));
    setMaxBuildDraft(String(cfg().maxBuildMinutes));
  });

  const UNSET = "__unset__";
  const javaHomeValue = () => cfg().javaHome || UNSET;

  const javaHomeOptions = () => {
    const opts = [
      { value: UNSET, label: t(locale(), "jdk_unset") },
      ...snap().jdks.map((j) => ({
        value: j.path,
        label: j.version ? `${j.version}  ${j.path}` : j.path,
      })),
    ];
    const cur = cfg().javaHome;
    if (cur && !opts.some((o) => o.value === cur)) {
      opts.push({ value: cur, label: cur });
    }
    return opts;
  };

  const browseJavaHome = async () => {
    const dir = await props.session.pickDirectory(t(locale(), "jdk_browse"));
    if (dir) void persist({ javaHome: dir }, "config_saved");
  };

  const addScanRoot = async () => {
    const dir = await props.session.pickDirectory(t(locale(), "jdk_add_root"));
    if (!dir) return;
    const roots = cfg().jdkRoots ?? [];
    if (roots.some((r) => r.toLowerCase() === dir.toLowerCase())) return;
    void persist({ jdkRoots: [...roots, dir] }, "config_saved");
  };

  const removeScanRoot = (root: string) => {
    const next = (cfg().jdkRoots ?? []).filter((r) => r !== root);
    if (next.length > 0) {
      void persist({ jdkRoots: next }, "config_saved");
    }
  };

  const persist = async (partial: Partial<QueueConfig>, okKey: "config_saved") => {
    try {
      await props.session.saveConfig(partial, t(locale(), okKey));
      if (partial.theme) setTheme(partial.theme);
      if (partial.density) setDensity(partial.density);
      toaster.show(t(locale(), okKey), "success");
    } catch (error) {
      toaster.show(ipcMessage(error), "error");
    }
  };

  return (
    <div class="yohu-settings">
      <YoChrome title={t(locale(), "settings_title")} />
      <div class="yohu-settings__body">
        <YoPanel title={t(locale(), "settings_appearance")}>
          <div class="yohu-settings__item">
            <ItemHead label={t(locale(), "language")} effect={t(locale(), "effect_now")} />
            <div class="yohu-settings__item-control">
              <YoSegmentedButton
                ariaLabel={t(locale(), "language")}
                value={cfg().locale}
                items={[
                  { value: "zh", label: t(locale(), "zh") },
                  { value: "en", label: t(locale(), "en") },
                ]}
                onChange={(value) => void persist({ locale: value as Locale }, "config_saved")}
              />
            </div>
          </div>
          <div class="yohu-settings__item">
            <ItemHead label={t(locale(), "theme")} effect={t(locale(), "effect_now")} />
            <div class="yohu-settings__item-control">
              <YoSelect
                value={cfg().theme}
                options={[
                  { value: "system", label: t(locale(), "theme_system") },
                  { value: "light", label: t(locale(), "theme_light") },
                  { value: "dark", label: t(locale(), "theme_dark") },
                ]}
                onChange={(value) => void persist({ theme: value as Theme }, "config_saved")}
              />
            </div>
          </div>
          <div class="yohu-settings__item">
            <ItemHead label={t(locale(), "density")} effect={t(locale(), "effect_now")} />
            <div class="yohu-settings__item-control">
              <YoSelect
                value={cfg().density}
                options={[
                  { value: "comfortable", label: t(locale(), "density_comfortable") },
                  { value: "compact", label: t(locale(), "density_compact") },
                ]}
                onChange={(value) => void persist({ density: value as Density }, "config_saved")}
              />
            </div>
          </div>
        </YoPanel>

        <YoPanel title={t(locale(), "settings_queue")}>
          <div class="yohu-settings__item">
            <ItemHead label={t(locale(), "max_lanes")} effect={t(locale(), "effect_now")} />
            <div class="yohu-settings__item-control yohu-settings__item-control--number">
              <YoTextField
                type="number"
                ariaLabel={t(locale(), "max_lanes")}
                value={lanesDraft()}
                onInput={setLanesDraft}
                onBlur={(value) => {
                  const raw = Math.floor(Number(value));
                  const n = Number.isNaN(raw) ? 0 : Math.min(8, Math.max(0, raw));
                  setLanesDraft(String(n));
                  if (n !== cfg().maxLanes) void persist({ maxLanes: n }, "config_saved");
                }}
              />
            </div>
            <div class="yohu-settings__item-hint">{t(locale(), "max_lanes_hint")}</div>
          </div>

          <div class="yohu-settings__item">
            <ItemHead label={t(locale(), "daemon_isolation")} effect={t(locale(), "effect_now")} />
            <div class="yohu-settings__item-control">
              <YoSelect
                value={cfg().daemonIsolation}
                options={[
                  { value: "auto", label: t(locale(), "daemon_auto") },
                  { value: "shared", label: t(locale(), "daemon_shared") },
                  { value: "perLane", label: t(locale(), "daemon_per_lane") },
                ]}
                onChange={(value) =>
                  void persist({ daemonIsolation: value as DaemonIsolation }, "config_saved")
                }
              />
            </div>
          </div>

          <div class="yohu-settings__item">
            <ItemHead label={t(locale(), "weight_budget")} effect={t(locale(), "effect_now")} />
            <div class="yohu-settings__item-control yohu-settings__item-control--number">
              <YoTextField
                type="number"
                ariaLabel={t(locale(), "weight_budget")}
                value={budgetDraft()}
                onInput={setBudgetDraft}
                onBlur={(value) => {
                  const n = Math.min(16, Math.max(1, Math.floor(Number(value)) || 4));
                  setBudgetDraft(String(n));
                  if (n !== cfg().weightBudget) void persist({ weightBudget: n }, "config_saved");
                }}
              />
            </div>
            <div class="yohu-settings__item-hint">{t(locale(), "weight_budget_hint")}</div>
          </div>

          <div class="yohu-settings__item">
            <ItemHead label={t(locale(), "min_free_ram")} effect={t(locale(), "effect_now")} />
            <div class="yohu-settings__item-control yohu-settings__item-control--number">
              <YoTextField
                type="number"
                ariaLabel={t(locale(), "min_free_ram")}
                value={ramDraft()}
                onInput={setRamDraft}
                onBlur={(value) => {
                  const n = Math.max(0, Math.floor(Number(value)) || 0);
                  setRamDraft(String(n));
                  if (n !== cfg().minFreeRamMb) void persist({ minFreeRamMb: n }, "config_saved");
                }}
              />
            </div>
            <div class="yohu-settings__item-hint">{t(locale(), "min_free_ram_hint")}</div>
          </div>

          <div class="yohu-settings__item">
            <ItemHead label={t(locale(), "idle_timeout")} effect={t(locale(), "effect_now")} />
            <div class="yohu-settings__item-control yohu-settings__item-control--number">
              <YoTextField
                type="number"
                ariaLabel={t(locale(), "idle_timeout")}
                value={idleDraft()}
                onInput={setIdleDraft}
                onBlur={(value) => {
                  const n = Math.max(30, Math.floor(Number(value)) || 360);
                  setIdleDraft(String(n));
                  if (n !== cfg().idleTimeoutSec)
                    void persist({ idleTimeoutSec: n }, "config_saved");
                }}
              />
            </div>
          </div>

          <div class="yohu-settings__item">
            <ItemHead label={t(locale(), "max_build_minutes")} effect={t(locale(), "effect_now")} />
            <div class="yohu-settings__item-control yohu-settings__item-control--number">
              <YoTextField
                type="number"
                ariaLabel={t(locale(), "max_build_minutes")}
                value={maxBuildDraft()}
                onInput={setMaxBuildDraft}
                onBlur={(value) => {
                  const n = Math.max(1, Math.floor(Number(value)) || 30);
                  setMaxBuildDraft(String(n));
                  if (n !== cfg().maxBuildMinutes)
                    void persist({ maxBuildMinutes: n }, "config_saved");
                }}
              />
            </div>
          </div>

          <div class="yohu-settings__item">
            <ItemHead label={t(locale(), "isolate_gradle_home")} effect={t(locale(), "effect_now")} />
            <div class="yohu-settings__item-control">
              <YoSwitch
                ariaLabel={t(locale(), "isolate_gradle_home")}
                checked={Boolean(cfg().isolateGradleUserHome)}
                onChange={(checked) =>
                  void persist({ isolateGradleUserHome: checked }, "config_saved")
                }
              />
            </div>
            <div class="yohu-settings__item-hint">{t(locale(), "isolate_gradle_home_hint")}</div>
          </div>

          <div class="yohu-settings__item">
            <ItemHead label={t(locale(), "data_folder")} effect={t(locale(), "effect_now")} />
            <PathOpenField
              path={snap().dataRoot}
              openLabel={t(locale(), "open")}
              onOpen={() => void props.session.openPath(snap().dataRoot)}
            />
          </div>
        </YoPanel>

        <YoPanel title={t(locale(), "settings_jdk")}>
          <div class="yohu-settings__item">
            <ItemHead label={t(locale(), "jdk")} effect={t(locale(), "effect_now")} />
            <div class="yohu-settings__item-control">
              <YoSelect
                value={javaHomeValue()}
                options={javaHomeOptions()}
                onChange={(value) =>
                  void persist({ javaHome: value === UNSET ? "" : value }, "config_saved")
                }
              />
              <YoButton variant="secondary" onClick={() => void browseJavaHome()}>
                {t(locale(), "jdk_browse")}
              </YoButton>
            </div>
            <div class="yohu-settings__item-hint">
              {cfg().javaHome
                ? snap().javaHome
                  ? snap().javaHome
                  : `${t(locale(), "jdk_missing")}  ${cfg().javaHome}`
                : t(locale(), "jdk_unset")}
            </div>
            <div class="yohu-settings__item-hint">{t(locale(), "jdk_hint")}</div>
          </div>
          <div class="yohu-settings__item">
            <ItemHead label={t(locale(), "jdk_well_known")} effect={t(locale(), "effect_now")} />
            <div class="yohu-settings__item-control">
              <YoSwitch
                ariaLabel={t(locale(), "jdk_well_known")}
                checked={cfg().scanWellKnownJdks !== false}
                onChange={(checked) => void persist({ scanWellKnownJdks: checked }, "config_saved")}
              />
            </div>
            <div class="yohu-settings__item-hint">{t(locale(), "jdk_well_known_hint")}</div>
          </div>
          <div class="yohu-settings__item">
            <ItemHead label={t(locale(), "jdk_scan_root")} effect={t(locale(), "effect_now")} />
            <div class="yohu-settings__item-control">
              <YoButton variant="secondary" onClick={() => void addScanRoot()}>
                {t(locale(), "jdk_add_root")}
              </YoButton>
              <YoButton variant="ghost" onClick={() => void props.session.refresh()}>
                {t(locale(), "jdk_rescan")}
              </YoButton>
            </div>
            <div class="yohu-settings__roots">
              <For each={cfg().jdkRoots}>
                {(root) => {
                  const parts = splitPathEnds(root);
                  return (
                    <div class="yohu-settings__root-row">
                      <div class="yohu-settings__path" title={root}>
                        <span class="yohu-settings__path-head">{parts.head}</span>
                        <span class="yohu-settings__path-tail">{parts.tail}</span>
                      </div>
                      <YoButton variant="ghost" onClick={() => removeScanRoot(root)}>
                        {t(locale(), "jdk_remove_root")}
                      </YoButton>
                    </div>
                  );
                }}
              </For>
            </div>
          </div>
          <div class="yohu-settings__item">
            <ItemHead label={t(locale(), "jdk_inventory")} effect={t(locale(), "effect_now")} />
            <Show
              when={snap().jdks.length > 0}
              fallback={<div class="yohu-settings__item-hint">{t(locale(), "jdk_inventory_empty")}</div>}
            >
              <div class="yohu-settings__inventory">
                <For each={snap().jdks}>
                  {(jdk) => (
                    <div class="yohu-settings__inventory-row" title={jdk.path}>
                      <span class="yohu-settings__inventory-ver">{jdk.version || jdk.major}</span>
                      <span class="yohu-settings__inventory-path">{jdk.path}</span>
                      <span class="yohu-settings__inventory-src">{jdk.source}</span>
                    </div>
                  )}
                </For>
              </div>
            </Show>
          </div>
        </YoPanel>

        <YoPanel title={t(locale(), "settings_setup")}>
          <div class="yohu-settings__item">
            <ItemHead label={t(locale(), "guard_mode")} effect={t(locale(), "effect_now")} />
            <div class="yohu-settings__item-control">
              <YoSelect
                value={cfg().guardMode}
                options={[
                  { value: "agentOnly", label: t(locale(), "guard_agent_only") },
                  { value: "strict", label: t(locale(), "guard_strict") },
                  { value: "off", label: t(locale(), "guard_off") },
                ]}
                onChange={(value) =>
                  void persist({ guardMode: value as GuardMode }, "config_saved")
                }
              />
              <YoButton
                variant="secondary"
                onClick={() =>
                  void props.session
                    .applySetup(t(locale(), "setup_done"))
                    .then(() => toaster.show(t(locale(), "setup_done"), "success"))
                    .catch((error) => toaster.show(ipcMessage(error), "error"))
                }
              >
                {t(locale(), "setup_apply")}
              </YoButton>
              <YoButton
                variant="ghost"
                onClick={() =>
                  void props.session
                    .teardownSetup(t(locale(), "setup_removed"))
                    .then(() => toaster.show(t(locale(), "setup_removed"), "success"))
                    .catch((error) => toaster.show(ipcMessage(error), "error"))
                }
              >
                {t(locale(), "setup_teardown")}
              </YoButton>
            </div>
            <div class="yohu-settings__item-hint">{t(locale(), "guard_hint")}</div>
            <div class="yohu-settings__item-hint">
              {snap()
                .setup.skills.filter((s) => s.hostExists)
                .map((s) => `${s.host}: ${s.installed ? "OK" : "—"}`)
                .join(" · ")}
            </div>
          </div>
        </YoPanel>

        <YoPanel title={t(locale(), "settings_about")}>
          <div class="yohu-settings__about">
            <img class="yohu-settings__about-icon" src={APP_ICON_SRC} alt="" />
            <div>
              <div class="yohu-settings__about-name">{t(locale(), "app_name")}</div>
              <div class="yohu-settings__item-hint">
                v{snap().identity.version} · Broker PID {snap().brokerPid || "—"}
              </div>
            </div>
          </div>
        </YoPanel>
      </div>
      <YoToaster toaster={toaster} />
    </div>
  );
};
