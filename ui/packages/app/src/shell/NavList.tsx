import { Component, For, Show } from "solid-js";

import { t, type Locale } from "@yohu/api";
import { Icon, YoIndicator } from "@yohu/ui";

import { systemModules, workspaceModules, type ModuleDescriptor } from "../registry";
import { queueStore } from "../stores/queue-store";

const NavItem: Component<{
  mod: ModuleDescriptor;
  activeId: string;
  locale: Locale;
  onNavigate: (id: string) => void;
}> = (props) => {
  const active = () => props.mod.id === props.activeId;
  const onItemKeyDown = (event: KeyboardEvent): void => {
    if (event.key === "Enter" || event.key === " ") {
      event.preventDefault();
      props.onNavigate(props.mod.id);
    }
  };

  return (
    <li>
      <button
        type="button"
        class="yohu-nav__item yohu-interactive yohu-focus-ring--inset"
        classList={{ "yohu-interactive--selected": active() }}
        tabIndex={active() ? 0 : -1}
        aria-current={active() ? "page" : undefined}
        onClick={() => props.onNavigate(props.mod.id)}
        onKeyDown={onItemKeyDown}
      >
        <span class="yohu-nav__icon">
          <Icon name={props.mod.icon} size={16} />
        </span>
        <span class="yohu-nav__title">{t(props.locale, props.mod.titleKey)}</span>
      </button>
    </li>
  );
};

export const NavList: Component<{
  activeId: string;
  onNavigate: (id: string) => void;
}> = (props) => {
  const locale = () => queueStore.state.snapshot.config.locale;
  return (
    <nav class="yohu-nav" aria-label={t(locale(), "nav_modules")}>
      <YoIndicator follow={props.activeId} variant="fill" />
      <div class="yohu-nav__modules">
        <div class="yohu-nav__caption">{t(locale(), "nav_modules")}</div>
        <ul class="yohu-nav__list">
          <For each={[...workspaceModules()]}>
            {(mod) => (
              <NavItem
                mod={mod}
                activeId={props.activeId}
                locale={locale()}
                onNavigate={props.onNavigate}
              />
            )}
          </For>
        </ul>
      </div>
      <Show when={systemModules().length > 0}>
        <div class="yohu-nav__footer">
          <hr class="yohu-nav__rule" />
          <ul class="yohu-nav__list" aria-label={t(locale(), "nav_system")}>
            <For each={[...systemModules()]}>
              {(mod) => (
                <NavItem
                  mod={mod}
                  activeId={props.activeId}
                  locale={locale()}
                  onNavigate={props.onNavigate}
                />
              )}
            </For>
          </ul>
        </div>
      </Show>
    </nav>
  );
};
