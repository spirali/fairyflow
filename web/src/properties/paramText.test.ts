import { describe, expect, it } from "vitest";
import type { ParamView } from "../connection/generated/ParamView";
import { paramChange, paramText } from "./paramText";

const param = (over: Partial<ParamView>): ParamView => ({
  name: "gap",
  type: "number",
  kind: "const",
  value: "10",
  text: null,
  keys: 0,
  min: 0,
  max: 80,
  editable: true,
  ...over,
});

describe("parameter rows", () => {
  it("shows values as typed and expressions with =", () => {
    expect(paramText(param({}))).toBe("10");
    expect(paramText(param({ type: "point", value: "[3,4]" }))).toBe("3, 4");
    expect(paramText(param({ kind: "expr", text: "slider.x / 10" }))).toBe("=slider.x / 10");
  });

  it("sets typed values, binds =expressions, and refuses what is not a value", () => {
    expect(paramChange(param({}), "24")).toEqual({ type: "param", action: "set", name: "gap", value: "24", text: null });
    expect(paramChange(param({}), "=slider.x")).toEqual({ type: "param", action: "bind", name: "gap", value: null, text: "slider.x" });
    expect(paramChange(param({}), "abc")).toBeNull();
  });

  it("takes a list as one typed item per line", () => {
    const items = param({ name: "items", type: "list:string", value: '["a"]', min: null, max: null });
    expect(paramChange(items, "push\npop\n")).toEqual({
      type: "param",
      action: "set",
      name: "items",
      value: '["push","pop"]',
      text: null,
    });
  });
});
