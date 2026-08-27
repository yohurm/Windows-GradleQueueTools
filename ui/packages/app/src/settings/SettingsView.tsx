/**
 * 设置面板：外观 / 队列 / 可选钩子 / 关于。
 * 钩子默认不安装；打开本页不会写入 init 文件。
 */

import { Component, createEffect, createSignal } from "solid-js";

import {
  APP_ICON_SRC,
  emptyConfig,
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

function patch(cfg: QueueConfig, partial: Partial<QueueConfig>): QueueConfig {
  return { ...cfg, ...partial };
}

export const SettingsView: Component<{ session: QueueSession }> = (props) => {
  const locale = () => props.session.snapshot.config.locale;
  const cfg = () => props.session.snapshot.config;
  const snap = () => props.session.snapshot;
  const [maxDraft, setMaxDraft] = createSignal(String(cfg().maxParallel));
  const [waitDraft, setWaitDraft] = createSignal(String(cfg().waitMinutes));
  const [javaDraft, setJavaDraft] = createSignal(cfg().javaHomeVar);

  createEffect(() => {
    setMaxDraft(String(cfg().maxParallel));
    setWaitDraft(String(cfg().waitMinutes));
    setJavaDraft(cfg().javaHomeVar);
  });

  const persist = async (next: QueueConfig, okKey: "config_saved") => {
    try {
      await props.session.saveConfig(next, t(locale(), okKey));
      setTheme(next.theme);
      setDensity(next.density);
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
                onChange={(value) => void persist(patch(cfg(), { locale: value as Locale }), "config_saved")}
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
                onChange={(value) => void persist(patch(cfg(), { theme: value as Theme }), "config_saved")}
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
                onChange={(value) => void persist(patch(cfg(), { density: value as Density }), "config_saved")}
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
                onChange={(value) => void persist(patch(cfg(), { defaultMode: value as QueueMode }), "config_saved")}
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
                  if (n !== cfg().maxParallel) void persist(patch(cfg(), { maxParallel: n }), "config_saved");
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
                  if (n !== cfg().waitMinutes) void persist(patch(cfg(), { waitMinutes: n }), "config_saved");
                }}
              />
            </div>
          </div>
          <div class="yohu-settings__item">
            <ItemHead label={t(locale(), "java_home_var")} effect={t(locale(), "effect_now")} />
            <div class="yohu-settings__item-control">
              <YoTextField
                ariaLabel={t(locale(), "java_home_var")}
                value={javaDraft()}
                onInput={setJavaDraft}
                onBlur={(value) => {
                  const next = value.trim() || emptyConfig().javaHomeVar;
                  setJavaDraft(next);
                  if (next !== cfg().javaHomeVar) void persist(patch(cfg(), { javaHomeVar: next }), "config_saved");
                }}
              />
            </div>
            <div class="yohu-settings__item-hint">
              {snap().javaHome
                ? `${t(locale(), "jdk")}  ${snap().javaHome}`
                : `${t(locale(), "jdk_missing")}  ${cfg().javaHomeVar}`}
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
