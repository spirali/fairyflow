import { act } from "react";
import { createRoot } from "react-dom/client";
import { afterEach, describe, expect, it } from "vitest";
import { useEditor } from "../connection/store";
import { ProblemsButton } from "./ProblemsButton";

(globalThis as { IS_REACT_ACT_ENVIRONMENT?: boolean }).IS_REACT_ACT_ENVIRONMENT = true;

function render() {
  const host = document.createElement("div");
  document.body.append(host);
  const root = createRoot(host);
  act(() => root.render(<ProblemsButton />));
  return { host, root };
}

describe("problem count", () => {
  afterEach(() => {
    document.body.innerHTML = "";
    useEditor.setState({ problems: [] });
  });

  it("shows no number when there are no problems", () => {
    const { host } = render();
    expect(host.querySelector("[data-testid=problem-count]")).toBeNull();
    expect(host.querySelector("button")?.title).toBe("No problems");
  });

  it("counts every problem", () => {
    const { host } = render();
    act(() =>
      useEditor.setState({
        problems: [
          { text: "drawing1.kra: Reference layer visible", element: "img1", scene: "s1", location: null },
          { text: "The font \"X\" was not found.", element: null, scene: "s1", location: null },
        ],
      }),
    );
    expect(host.querySelector("[data-testid=problem-count]")?.textContent).toBe("2");
    expect(host.querySelector("button")?.title).toBe("2 problems");
  });
});
