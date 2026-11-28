import { mkdirSync, rmSync, writeFileSync } from "node:fs";
import { join } from "node:path";
import { type Page, expect } from "@playwright/test";
import { test } from "./support/test";
import { FILL, BACKGROUND, expectPixel, launch, open, tempProject } from "./support/editor";
import { log, run, selectInTree, value } from "./support/panel";

// Feature 029: save in your own editor and see the slide update.

/** A generator whose one rectangle is `height` high, in a module of its own. */
const stack = (height: number | string) => `import fairyflow as ff
from fairyflow import Rect

@ff.component
def stack(c, n: int = 1):
    c.add(Rect(w=c.w, h=${height}), at=(0, 0))
`;

const question = (page: Page) => page.getByTestId("trust-question");

function projectWith(files: Record<string, string>): string {
  const root = tempProject();
  mkdirSync(join(root, "components"), { recursive: true });
  for (const [file, text] of Object.entries(files)) writeFileSync(join(root, file), text);
  return root;
}

async function trust(page: Page) {
  await question(page).getByRole("button", { name: "Trust and run" }).click();
  await expect(question(page)).toHaveCount(0);
}

test("a save rebuilds the component, and a failed save leaves it", async ({ page }) => {
  const root = projectWith({
    "components/stack.py": stack(100),
    "prologue.py": "from components.stack import stack\n",
  });
  const file = join(root, "components/stack.py");
  const editor = await launch(root);
  await open(page, editor);
  await trust(page);
  await run(page, 'Component("stack", x=200, y=200, w=300, h=400)');
  await expectPixel(page, 350, 250, FILL);
  await expectPixel(page, 350, 450, BACKGROUND);

  writeFileSync(file, stack(350));
  await expectPixel(page, 350, 450, FILL);
  await expect(log(page)).toContainText("Reloaded components/stack.py");

  writeFileSync(file, stack("10 +"));
  const mark = page.getByTestId("code-mark");
  await expect(mark).toHaveAttribute("data-state", "failed");
  await expect(page.getByTestId("code-failed")).toContainText("using the last working version");
  await expect(page.getByTestId("code-failed")).toContainText("components/stack.py:6");
  await expectPixel(page, 350, 450, FILL);

  writeFileSync(file, stack(100));
  await expect(mark).toHaveCount(0);
  await expect(page.getByTestId("code-failed")).toHaveCount(0);
  await expectPixel(page, 350, 450, BACKGROUND);
});

test("nothing runs before the answer, and a change made while closed is listed", async ({ page }) => {
  const root = projectWith({
    "components/words.py": 'WORD = "marker-one"\n',
    "prologue.py": "from components.words import WORD\nprint(WORD)\n",
  });
  let editor = await launch(root);
  await open(page, editor);
  await expect(question(page)).toContainText("Trust this folder");
  await expect(question(page).getByTestId("trust-files")).toContainText("components/words.py");
  await expect(page.getByTestId("code-mark")).toHaveAttribute("data-state", "untrusted");
  await expect(log(page).locator('[data-kind="output"]')).toHaveCount(0);
  await trust(page);
  await expect(log(page).locator('[data-kind="output"]')).toHaveText("marker-one");
  await editor.stop();

  writeFileSync(join(root, "components/words.py"), 'WORD = "marker-two"\n');
  writeFileSync(join(root, "components/more.py"), "");
  editor = await launch(root);
  await open(page, editor);
  const changes = question(page).getByTestId("trust-changes");
  await expect(changes).toContainText("changed: components/words.py");
  await expect(changes).toContainText("added: components/more.py");
  await expect(log(page)).not.toContainText("marker-two");
  await trust(page);
  await expect(log(page)).toContainText("marker-two");
  await expect(await value(page, "WORD")).toHaveText("marker-two");
  rmSync(join(root, "components/more.py"));
  await expect(log(page)).toContainText("Reloaded components/more.py");
  await expect(question(page)).toHaveCount(0);
});

test("an error links to its line, and Edit code needs the generator", async ({ page }) => {
  const root = projectWith({
    "components/stack.py": stack(100),
    "prologue.py": "from components.stack import stack\n",
  });
  const editor = await launch(root);
  await open(page, editor);
  await trust(page);
  await run(page, 'Component("stack", x=200, y=200, w=300, h=400)');
  await selectInTree(page, "component1");
  const editCode = page.getByTestId("edit-code");
  await expect(editCode).toBeEnabled();
  await expect(editCode).toHaveAttribute("title", "components/stack.py:5");
  const noProgram = page.getByRole("status").filter({ hasText: "No program is set for Python files" });
  await editCode.click();
  await expect(noProgram.filter({ hasText: "components/stack.py:5" })).toBeVisible();

  writeFileSync(join(root, "components/stack.py"), stack("10 +"));
  await log(page).getByTestId("code-link").filter({ hasText: 'File "components/stack.py", line 6' }).click();
  await expect(noProgram.filter({ hasText: "components/stack.py:6" })).toBeVisible();

  await run(page, 'ff.unregister_component("stack")');
  await selectInTree(page, "component1");
  await expect(editCode).toBeDisabled();
  await expect(editCode).toHaveAttribute("title", /'stack' is not registered/);
});
