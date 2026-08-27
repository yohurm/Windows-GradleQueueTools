import { Component, createSignal, onCleanup, onMount } from "solid-js";

import { ModuleId } from "@yohu/api";
import { setDensity, setTheme } from "@yohu/ui";

import { registerModule } from "./registry";
import { SettingsView } from "./settings/SettingsView";
import { AppLayout } from "./shell/AppLayout";
import {
  listenWindowResize,
  windowClose,
  windowIsMaximized,
  windowMinimize,
  windowToggleMaximize,
} from "./shell/window-chrome";
import { SNAPSHOT_POLL_MS, queueStore } from "./stores/queue-store";

registerModule({
  id: ModuleId.Settings,
  titleKey: "nav_settings",
  icon: "settings",
  kind: "system",
  Component: SettingsView,
});

export const App: Component = () => {
  const [activeModuleId, setActiveModuleId] = createSignal(ModuleId.Queue);
  const [maximized, setMaximized] = createSignal(false);

  onMount(() => {
    const applyLook = (): void => {
      setTheme(queueStore.state.snapshot.config.theme);
      setDensity(queueStore.state.snapshot.config.density);
    };
    applyLook();
    void queueStore.refresh().then(applyLook);

    const timer = window.setInterval(() => {
      void queueStore.refresh().then(applyLook);
    }, SNAPSHOT_POLL_MS);
    onCleanup(() => window.clearInterval(timer));

    const syncMaximized = (): void => {
      void windowIsMaximized().then(setMaximized);
    };
    syncMaximized();
    let unlistenResize: (() => void) | undefined;
    void listenWindowResize(syncMaximized).then((fn) => {
      unlistenResize = fn;
    });
    onCleanup(() => unlistenResize?.());
  });

  return (
    <AppLayout
      activeModuleId={activeModuleId}
      onNavigate={setActiveModuleId}
      maximized={maximized()}
      onMinimize={() => void windowMinimize()}
      onToggleMaximize={() => {
        void windowToggleMaximize().then(() => void windowIsMaximized().then(setMaximized));
      }}
      onClose={() => void windowClose()}
    />
  );
};
