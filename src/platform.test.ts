import { afterEach, describe, expect, it, vi } from "vitest";
import windowsConfig from "../src-tauri/tauri.conf.json";
import macConfig from "../src-tauri/tauri.macos.conf.json";

const on = async (userAgent: string) => {
  vi.resetModules();
  vi.stubGlobal("navigator", { userAgent });
  return { ...(await import("./platform")), ...(await import("./settings")) };
};

afterEach(() => vi.unstubAllGlobals());

describe("platform", () => {
  it("offers Safari only on a Mac", async () => {
    const mac = await on("Mozilla/5.0 (Macintosh; Intel Mac OS X 10_15_7) AppleWebKit/605.1.15 (KHTML, like Gecko)");
    expect(mac.isMac).toBe(true);
    expect(mac.cookieBrowsers[0]).toEqual(["safari", "Safari"]);
    expect(mac.parseSettings('{"cookies":"safari"}').cookies).toBe("safari");

    const windows = await on("Mozilla/5.0 (Windows NT 10.0; Win64; x64) AppleWebKit/537.36 Chrome/140.0.0.0 Safari/537.36 Edg/140.0.0.0");
    expect(windows.isMac).toBe(false);
    expect(windows.cookieBrowsers.map(([id]) => id)).not.toContain("safari");
    expect(windows.parseSettings('{"cookies":"safari"}').cookies).toBe("none");
  });

  // The window of the Mac has its own file, which replaces the whole window of the other.
  it("has the same window on both systems apart from its bar", () => {
    const { decorations, ...windows } = windowsConfig.app.windows[0];
    const { titleBarStyle, hiddenTitle, trafficLightPosition, ...mac } = macConfig.app.windows[0];
    expect(mac).toEqual(windows);
    expect([decorations, titleBarStyle, hiddenTitle]).toEqual([false, "Overlay", true]);
    expect(trafficLightPosition).toBeDefined();
  });
});
