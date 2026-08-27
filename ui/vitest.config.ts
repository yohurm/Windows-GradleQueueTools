import { defineConfig } from "vitest/config";
import solid from "vite-plugin-solid";

export default defineConfig({
  plugins: [solid()],
  test: {
    environment: "jsdom",
    globals: true,
    include: ["packages/**/src/**/*.test.{ts,tsx}"],
    css: false,
  },
  resolve: {
    conditions: ["browser"],
  },
});
