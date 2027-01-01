import { expect, it } from "vitest";
import { themeFrom } from "./theme";

it("is dark until light is chosen", () => {
  for (const saved of [null, "", "dark", "odd"]) expect(themeFrom(saved), String(saved)).toBe("dark");
  expect(themeFrom("light")).toBe("light");
});
