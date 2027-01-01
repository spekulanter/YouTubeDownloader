import { expect, it } from "vitest";
import { isDue } from "./daily";

it("is due once the time has come and never stays stuck", () => {
  const now = 1_800_000_000_000;
  const hour = 3_600_000;
  for (const saved of [null, "", "odd", "NaN", String(now), String(now - hour), String(now + 25 * hour)]) expect(isDue(saved, now), String(saved)).toBe(true);
  for (const saved of [String(now + 1), String(now + hour), String(now + 24 * hour)]) expect(isDue(saved, now), saved).toBe(false);
});
