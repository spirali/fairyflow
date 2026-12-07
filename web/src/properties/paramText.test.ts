import { describe, expect, it } from "vitest";
import type { ParamView } from "../connection/generated/ParamView";
import { choiceOptions, paramActions, paramChange, paramText } from "./paramText";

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
  source: "static",
  choices: [],
  invalid_choice: false,
  carry: null,
  carry_available: false,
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

describe("parameter menus", () => {
  // The carry items have their own test below.
  const ids = (p: ParamView, disabled = false) =>
    paramActions(p, disabled)
      .map((a) => a.id)
      .filter((id) => !id.includes("carry"));

  it("offer what a variable's menu offers for where the value comes from", () => {
    expect(ids(param({}))).toEqual(["add-key", "set-expression"]);
    expect(ids(param({ kind: "keys", keys: 2, source: "on_key" }))).toEqual(["remove-key"]);
    expect(ids(param({ kind: "keys", keys: 2, source: "interpolated" }))).toEqual(["add-key"]);
    expect(ids(param({ kind: "expr", text: "5", source: "bound" }))).toEqual(["edit-expression", "unbind"]);
  });

  it("remove the key under the playhead, and unbind to the value now", () => {
    const [remove] = paramActions(param({ kind: "keys", keys: 2, source: "on_key" }), false);
    expect(remove.change).toEqual({ type: "param", action: "remove_key", name: "gap", value: null, text: null });
    const [, unbind] = paramActions(param({ kind: "expr", text: "5", value: "5", source: "bound" }), false);
    expect(unbind.change).toEqual({ type: "param", action: "set", name: "gap", value: "5", text: null });
  });

  it("are empty for a list or a locked parameter", () => {
    expect(ids(param({ type: "list:string", value: "[]" }))).toEqual([]);
    expect(ids(param({}), true)).toEqual([]);
  });
});

describe("choice parameters", () => {
  const axis = (over: Partial<ParamView> = {}) =>
    param({ name: "axis", type: "string", value: '"x"', min: null, max: null, choices: ["", "x", "z"], ...over });

  it("lists the values in order and shows the empty one as (none)", () => {
    expect(choiceOptions(axis()).map((o) => o.label)).toEqual(["(none)", "x", "z"]);
  });

  it("adds a disabled entry for a stored value that is no longer allowed", () => {
    const options = choiceOptions(axis({ value: '"h"', invalid_choice: true }));
    expect(options.at(-1)).toEqual({ value: "h", label: "h (not allowed)", disabled: true });
  });

  it("picking a value sets it", () => {
    expect(paramChange(axis(), "z")).toMatchObject({ action: "set", value: '"z"' });
  });
});

describe("carry", () => {
  it("offers carrying a parameter the generator reports as an output, and removing it", () => {
    const base = param({ name: "theta" });
    const carry = (p: ParamView) => paramActions(p, false).find((a) => a.id === "carry");
    expect(carry({ ...base, carry_available: true })?.change).toMatchObject({ action: "carry", name: "theta" });
    const refused = carry(base);
    expect(refused?.disabled).toBe(true);
    expect(refused?.title).toBe("the generator reports no output named theta");
    expect(paramActions({ ...base, carry: "self.outputs.previous.theta" }, false).map((a) => a.id)).toContain(
      "remove-carry",
    );
  });
});
