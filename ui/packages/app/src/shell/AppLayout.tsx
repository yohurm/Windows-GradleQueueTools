/**
 * 工作台主布局：窗口铬 + 侧栏导航 + 内容区 + 状态栏。
 * 模块只收 QueueSession；禁止模块 import 壳 store。
 */

import { type Component, Show, createEffect, createSignal } from "solid-js";

import { APP_ICON_SRC, t, type QueueSession } from "@yohu/api";
import { YoContextMenuHost, YoIconButton, YoPresence, YoTitleBar, closeContextMenu, shouldSkipMotion } from "@yohu/ui";

import { modules, type ModuleDescriptor } from "../registry";
import { queueStore, sessionFromStore } from "../stores/queue-store";
import { NavList } from "./NavList";
import { StatusBar } from "./StatusBar";
import "./shell.css";

const ModuleStage: Component<{
  current: ModuleDescriptor | undefined;
  session: QueueSession;
}> = (props) => {
  const [shown, setShown] = createSignal<ModuleDescriptor | undefined>(props.current);
  const [gate, setGate] = createSignal(true);

  createEffect(() => {
    const next = props.current;
    const cur = shown();
    if (next?.id === cur?.id) return;
    if (!cur || shouldSkipMotion()) {
      setShown(next);
      setGate(true);
      return;
    }
    setGate(false);
  });

  return (
    <YoPresence
      when={gate()}
      recipe="fade"
      onExitComplete={() => {
        setShown(props.current);
        setGate(true);
      }}
    >
      <Show when={shown()} keyed>
        {(mod) => {
          const View = mod.Component;
          return <View session={props.session} />;
        }}
      </Show>
    </YoPresence>
  );
};

export const AppLayout: Component<{
  activeModuleId: () => string;
  onNavigate: (id: string) => void;
  maximized?: boolean;
  onMinimize?: () => void;
  onToggleMaximize?: () => void;
  onClose?: () => void;
}> = (props) => {
  const current = () => modules().find((m) => m.id === props.activeModuleId());
  const [railOpen, setRailOpen] = createSignal(true);
  const locale = () => queueStore.state.snapshot.config.locale;
  const session = () => sessionFromStore();

  createEffect(() => {
    props.activeModuleId();
    closeContextMenu();
  });

  return (
    <div class="yohu-window">
      <YoTitleBar
        title={t(locale(), "app_name")}
        logoSrc={APP_ICON_SRC}
        maximized={props.maximized}
        onMinimize={props.onMinimize}
        onToggleMaximize={props.onToggleMaximize}
        onClose={props.onClose}
        actions={
          <YoIconButton
            icon="sidebar"
            title={railOpen() ? t(locale(), "rail_collapse") : t(locale(), "rail_expand")}
            aria-expanded={railOpen()}
            onClick={() => setRailOpen((open) => !open)}
          />
        }
      />
      <div
        class="yohu-layout yohu-recipe-rail"
        classList={{ "yohu-layout--rail-collapsed": !railOpen() }}
      >
        <aside class="yohu-layout__rail" inert={!railOpen() ? true : undefined}>
          <div class="yohu-layout__rail-inner">
            <NavList activeId={props.activeModuleId()} onNavigate={props.onNavigate} />
          </div>
        </aside>
        <main class="yohu-layout__content">
          <ModuleStage current={current()} session={session()} />
        </main>
        <StatusBar />
      </div>
      <YoContextMenuHost />
    </div>
  );
};
