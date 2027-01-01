import { describe, expect, it } from "vitest";
import { defaultSettings, parseSettings, type Settings } from "./settings";

describe("parseSettings", () => {
  it("brings back everything that was saved", () => {
    const saved: Settings = {
      outputDir: "D:\\Stiahnuté\\české videá",
      mode: "audio",
      quality: "1080",
      container: "mp4-h264",
      audioFormat: "opus",
      codec: "h264",
      subtitles: true,
      autoSubtitles: true,
      subtitleLanguages: "cs,en.*",
      thumbnail: false,
      cookies: "firefox",
      parallel: 3,
      checkUpdates: false,
      notifications: false,
      offerCopied: false,
      updateYtDlp: false,
    };
    expect(parseSettings(JSON.stringify(saved))).toEqual(saved);
  });

  it("starts with the defaults when nothing usable was saved", () => {
    for (const raw of [null, "", "{", "null", "42", "[]", '"text"']) {
      expect(parseSettings(raw)).toEqual(defaultSettings);
    }
  });

  it("replaces only the values the backend would refuse", () => {
    const raw = JSON.stringify({
      outputDir: "D:\\Videá",
      quality: "144",
      codec: 7,
      subtitles: "yes",
      subtitleLanguages: "sk; rm",
      cookies: "opera",
      parallel: 50,
      unknown: true,
    });
    expect(parseSettings(raw)).toEqual({ ...defaultSettings, outputDir: "D:\\Videá" });
  });
});
