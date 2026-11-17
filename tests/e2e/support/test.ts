import { test as base } from "@playwright/test";
import { stopAll } from "./launch";

/**
 * Playwright's `test`, which also stops every editor a test launched once it ends, passed or
 * failed. Leftover editors would hold memory and inotify instances until the worker exits.
 */
export const test = base.extend<{ stopEditors: void }>({
  stopEditors: [
    async ({}, use) => {
      await use();
      await stopAll();
    },
    { auto: true },
  ],
});
