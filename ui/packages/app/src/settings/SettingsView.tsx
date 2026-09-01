/**
 * 设置面板：外观 / 队列 / 可选钩子 / 关于。
 * 钩子默认不安装；打开本页不会写入 init 文件。
 */

import { Component, For, Show, createEffect, createSignal } from "solid-js";

import {
  APP_ICON_SRC,
  ipcMessage,
  splitPathEnds,
  t,
  type Density,
  type Locale,
  type QueueConfig,
  type QueueMode,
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
  const [maxDraft, setMaxDraft] = createSignal(String(cfg().maxParallel));
  const [waitDraft, setWaitDraft] = createSignal(String(cfg().waitMinutes));

  createEffect(() => {
    setMaxDraft(String(cfg().maxParallel));
    setWaitDraft(String(cfg().waitMinutes));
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
    void persist({ jdkRoots: next.length ? next : [cfg().jdkRoot] }, "config_saved");
  };

  /** 只提交改动的字段，避免用过期快照覆盖并发的 CLI 配置修改。 */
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
            <ItemHead label={t(locale(), "mode")} effect={t(locale(), "effect_now")} />
            <div class="yohu-settings__item-control">
              <YoSegmentedButton
                ariaLabel={t(locale(), "mode")}
                value={cfg().defaultMode}
                items={[
                  { value: "Serial", label: t(locale(), "serial") },
                  { value: "Parallel", label: t(locale(), "parallel") },
                ]}
                onChange={(value) => void persist({ defaultMode: value as QueueMode }, "config_saved")}
              />
            </div>
            <div class="yohu-settings__item-hint">{t(locale(), "parallel_hint")}</div>
          </div>
          <div class="yohu-settings__item">
            <ItemHead label={t(locale(), "max_parallel")} effect={t(locale(), "effect_now")} />
            <div class="yohu-settings__item-control yohu-settings__item-control--number">
              <YoTextField
                type="number"
                ariaLabel={t(locale(), "max_parallel")}
                value={maxDraft()}
                onInput={setMaxDraft}
                onBlur={(value) => {
                  const n = Math.max(1, Math.floor(Number(value)) || 1);
                  setMaxDraft(String(n));
                  if (n !== cfg().maxParallel) void persist({ maxParallel: n }, "config_saved");
                }}
              />
            </div>
          </div>
          <div class="yohu-settings__item">
            <ItemHead label={t(locale(), "wait_minutes")} effect={t(locale(), "effect_now")} />
            <div class="yohu-settings__item-control yohu-settings__item-control--number">
              <YoTextField
                type="number"
                ariaLabel={t(locale(), "wait_minutes")}
                value={waitDraft()}
                onInput={setWaitDraft}
                onBlur={(value) => {
                  const n = Math.max(1, Math.floor(Number(value)) || 1);
                  setWaitDraft(String(n));
                  if (n !== cfg().waitMinutes) void persist({ waitMinutes: n }, "config_saved");
                }}
              />
            </div>
          </div>
          <div class="yohu-settings__item">
            <ItemHead label={t(locale(), "slots_folder")} effect={t(locale(), "effect_now")} />
            <PathOpenField
              path={snap().slotRoot}
              openLabel={t(locale(), "open")}
              onOpen={() => void props.session.openPath(snap().slotRoot)}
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
              <For each={cfg().jdkRoots ?? [cfg().jdkRoot]}>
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

        <YoPanel title={t(locale(), "settings_hook")}>
          <div class="yohu-settings__item">
            <ItemHead
              label={snap().hookInstalled ? t(locale(), "hook_on") : t(locale(), "hook_off")}
              effect={t(locale(), "effect_now")}
            />
            <div class="yohu-settings__item-control">
              <YoButton
                variant="secondary"
                onClick={() =>
                  void props.session
                    .installHook(t(locale(), "hook_installed"))
                    .then(() => toaster.show(t(locale(), "hook_installed"), "success"))
                    .catch((error) => toaster.show(ipcMessage(error), "error"))
                }
              >
                {t(locale(), "install_hook")}
              </YoButton>
              <YoButton
                variant="ghost"
                onClick={() =>
                  void props.session
                    .uninstallHook(t(locale(), "hook_removed"))
                    .then(() => toaster.show(t(locale(), "hook_removed"), "success"))
                    .catch((error) => toaster.show(ipcMessage(error), "error"))
                }
              >
                {t(locale(), "remove_hook")}
              </YoButton>
            </div>
            <div class="yohu-settings__item-hint">{t(locale(), "hook_default")}</div>
          </div>
          <div class="yohu-settings__item">
            <ItemHead label={t(locale(), "hook_path")} effect={t(locale(), "effect_now")} />
            <PathOpenField
              path={snap().hookPath}
              openLabel={t(locale(), "open")}
              onOpen={() => void props.session.openPath(snap().hookPath)}
            />
          </div>
        </YoPanel>

        <YoPanel title={t(locale(), "settings_about")}>
          <div class="yohu-settings__about">
            <img class="yohu-settings__about-icon" src={APP_ICON_SRC} alt="" />
            <div>
              <div class="yohu-settings__about-name">{t(locale(), "app_name")}</div>
              <div class="yohu-settings__item-hint">v{snap().identity.version}</div>
            </div>
          </div>
        </YoPanel>
      </div>
      <YoToaster toaster={toaster} />
    </div>
  );
};
