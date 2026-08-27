import { defineContextMenu } from "@yohu/ui";

export type QueueMenuAction = "up" | "down" | "remove";

export interface QueueMenuCtx {
  canMove: boolean;
  up: () => void;
  down: () => void;
  remove: () => void;
  labels: { up: string; down: string; remove: string };
}

export const queueRowMenu = defineContextMenu<QueueMenuCtx, QueueMenuAction>({
  id: "queue.row",
  items: (ctx) => [
    { id: "up", label: ctx.labels.up, disabled: !ctx.canMove },
    { id: "down", label: ctx.labels.down, disabled: !ctx.canMove },
    { id: "remove", label: ctx.labels.remove, danger: true, disabled: !ctx.canMove },
  ],
  onSelect: (id, ctx) => {
    switch (id) {
      case "up":
        ctx.up();
        return;
      case "down":
        ctx.down();
        return;
      case "remove":
        ctx.remove();
        return;
      default: {
        const _gone: never = id;
        return _gone;
      }
    }
  },
});
