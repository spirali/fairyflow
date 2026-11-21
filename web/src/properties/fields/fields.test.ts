import { describe, expect, it } from "vitest";
import { joinColor, splitColor } from "./ColorField";
import { boundCommit } from "./BoundField";
import { displayValue, formatNumber, isColorText, lengthUnit, parseNumber, stepFor, stepped } from "./format";

describe("number fields", () => {
  it("parse typed numbers and reject anything else", () => {
    expect(parseNumber(" 12.5 ")).toBe(12.5);
    expect(parseNumber("-3")).toBe(-3);
    expect(parseNumber("")).toBeNull();
    expect(parseNumber("wide")).toBeNull();
  });

  it("step by 1 px, 1° or 0.01, and Shift makes ten steps", () => {
    expect(stepFor("w")).toBe(1);
    expect(stepFor("rotation")).toBe(1);
    expect(stepFor("opacity")).toBe(0.01);
    expect(stepFor("scale")).toBe(0.01);
    expect(stepped(100, "w", 1)).toBe(101);
    expect(stepped(100, "w", -10)).toBe(90);
    expect(stepped(0.5, "opacity", 1)).toBe(0.51);
    expect(stepped(0.5, "opacity", 10)).toBe(0.6);
  });

  it("show two decimals without trailing zeros", () => {
    expect(formatNumber(1.005)).toBe("1");
    expect(formatNumber(12.3456)).toBe("12.35");
    expect(formatNumber(-0.001)).toBe("0");
    expect(formatNumber(40)).toBe("40");
  });
});

describe("color fields", () => {
  it("accept the forms the console accepts", () => {
    expect(isColorText("#ff8800")).toBe(true);
    expect(isColorText("#ff880080")).toBe(true);
    expect(isColorText("#f80")).toBe(true);
    expect(isColorText("red")).toBe(true);
    expect(isColorText("#ff88")).toBe(false);
    expect(isColorText("rgb(1,2,3)")).toBe(false);
  });

  it("split and join a color with its opacity", () => {
    expect(splitColor("#ff8800")).toEqual({ hex: "#ff8800", alpha: 1 });
    expect(splitColor("#FF880080").hex).toBe("#ff8800");
    expect(splitColor("#ff880080").alpha).toBeCloseTo(0.502, 2);
    expect(joinColor("#ff8800", 1)).toBe("#ff8800");
    expect(joinColor("#ff8800", 0.5)).toBe("#ff880080");
  });
});

describe("length fields", () => {
  it("switch the unit menu to match what is typed", () => {
    expect(lengthUnit("300")).toBe("px");
    expect(lengthUnit("fill")).toBe("fill");
    expect(lengthUnit("rel(0.5)")).toBe("relative");
    expect(lengthUnit("rel(1, -40)")).toBe("relative");
    expect(lengthUnit("wide")).toBeNull();
  });
});

describe("expression text in a field (feature 017)", () => {
  it("is text that starts with =", async () => {
    const { isExpressionText, expressionOf, describeError } = await import("./expression");
    expect(isExpressionText("=title.y + 50")).toBe(true);
    expect(isExpressionText("  = 5")).toBe(true);
    expect(isExpressionText("50")).toBe(false);
    expect(expressionOf("= title.y + 50 ")).toBe("title.y + 50");
    expect(describeError({ start: 9, end: 9, message: "expected a value", unknown_name: false })).toBe(
      "expected a value (at 9)",
    );
    expect(describeError({ start: 0, end: 6, message: "unknown name `nosuch`", unknown_name: true })).toBe(
      "unknown name `nosuch`",
    );
  });
});

describe("bound fields", () => {
  it("show the value as the panel formats it", () => {
    expect(displayValue({ type: "number", value: 100 })).toBe("100");
    expect(displayValue({ type: "length", px: 12.345, rel: null, fill: false })).toBe("12.35");
    expect(displayValue({ type: "color", value: "#ff8800" })).toBe("#ff8800");
    expect(displayValue({ type: "pair", value: [1, 2.5] })).toBe("(1, 2.5)");
    expect(displayValue({ type: "mixed" })).toBe("");
  });

  it("send an expression for text starting with =, and a plain value otherwise", () => {
    const row = { member: "w", binding: { key: "w", text: "a.w / 2", error: null, source: null, note: null } };
    expect(boundCommit("= a.w / 4", row)).toEqual({ type: "expression", own: "w", text: "a.w / 4" });
    expect(boundCommit("80", row)).toEqual({ type: "set", member: "w", value: 80 });
    expect(boundCommit("  ", row)).toBeNull();
    // Several targets bound differently have no shared binding: the row's member is the key.
    expect(boundCommit("=a.w", { member: "w", binding: null })).toEqual({
      type: "expression",
      own: "w",
      text: "a.w",
    });
  });
});
