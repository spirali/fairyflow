import { describe, expect, it } from "vitest";
import type { VariableView } from "../connection/generated/VariableView";
import { variableAction, variableActions } from "./VariablesSection";

function variable(over: Partial<VariableView>): VariableView {
  return {
    name: "hours",
    type: "number",
    kind: "const",
    text: null,
    value: "3",
    keys: 0,
    error: null,
    source: "static",
    ...over,
  } as VariableView;
}

const ids = (v: VariableView, readOnly = false) => variableActions(v, readOnly).map((a) => a.id);

describe("variableActions", () => {
  it("offers a first key and an expression on a plain variable", () => {
    expect(ids(variable({}))).toEqual(["add-key", "set-expression"]);
    expect(variableActions(variable({}), false)[0].change).toEqual({
      type: "variable",
      action: "key",
      name: "hours",
      ty: "number",
      text: "3",
    });
  });

  it("offers key removal on a key and a new key between keys", () => {
    expect(ids(variable({ kind: "keys", source: "on_key" }))).toEqual(["remove-key"]);
    expect(ids(variable({ kind: "keys", source: "interpolated" }))).toEqual(["add-key"]);
  });

  it("offers expression actions, never a key, on a computed variable", () => {
    const computed = variable({ kind: "expr", text: "a + 1", source: "bound" });
    expect(ids(computed)).toEqual(["edit-expression", "unbind"]);
    expect(ids({ ...computed, source: "bound_error" })).toEqual(["edit-expression", "unbind"]);
  });

  it("offers nothing when read only", () => {
    expect(ids(variable({}), true)).toEqual([]);
  });
});

describe("variableAction", () => {
  it("keys a keyed variable for a typed value and replaces the keys for an expression", () => {
    expect(variableAction({ kind: "keys" }, "90")).toBe("key");
    expect(variableAction({ kind: "keys" }, "=a + 1")).toBe("set");
    expect(variableAction({ kind: "const" }, "90")).toBe("set");
  });
});
