import type { Component } from "solid-js";

import type { QueueSession, StringKey } from "@yohu/api";
import type { IconName } from "@yohu/ui";

export type ModuleKind = "workspace" | "system";

export interface ModuleDescriptor {
  id: string;
  titleKey: StringKey;
  icon: IconName;
  kind?: ModuleKind;
  Component: Component<{ session: QueueSession }>;
}

const registry: ModuleDescriptor[] = [];

export function registerModule(descriptor: ModuleDescriptor): void {
  if (registry.some((m) => m.id === descriptor.id)) {
    throw new Error(`模块重复注册: ${descriptor.id}`);
  }
  registry.push(descriptor);
}

export function modules(): readonly ModuleDescriptor[] {
  return registry;
}

function kindOf(mod: ModuleDescriptor): ModuleKind {
  return mod.kind ?? "workspace";
}

export function workspaceModules(): readonly ModuleDescriptor[] {
  return registry.filter((m) => kindOf(m) === "workspace");
}

export function systemModules(): readonly ModuleDescriptor[] {
  return registry.filter((m) => kindOf(m) === "system");
}
