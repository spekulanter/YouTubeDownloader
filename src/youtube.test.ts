import { expect, it } from "vitest";
import { isVideoLink } from "./youtube";

it("knows every kind of YouTube link the backend takes", () => {
  for (const link of [
    "https://www.youtube.com/watch?v=aqz-KE-bpKQ",
    "https://youtube.com/watch?v=aqz-KE-bpKQ&t=10s",
    "https://m.youtube.com/watch?v=aqz-KE-bpKQ",
    "https://music.youtube.com/watch?v=dQw4w9WgXcQ&si=abc",
    "https://youtu.be/aqz-KE-bpKQ?si=abc",
    "https://www.youtube.com/shorts/F0QyPFRKllQ",
    "https://www.youtube.com/live/abc",
    "https://www.youtube-nocookie.com/embed/aqz-KE-bpKQ",
    "  https://WWW.YouTube.com/watch?v=aqz-KE-bpKQ\n",
  ]) expect(isVideoLink(link), link).toBe(true);
});

it("does not load anything else by itself", () => {
  for (const link of [
    "", "youtube", "aqz-KE-bpKQ", "https://", "https://www.youtube.com", "https://music.youtube.com/",
    "http://www.youtube.com/watch?v=aqz-KE-bpKQ",
    "https://youtube.com.example.test/watch?v=aqz-KE-bpKQ",
    "https://notyoutube.com/watch?v=aqz-KE-bpKQ",
    "https://example.test/?u=https://youtube.com/watch?v=aqz-KE-bpKQ",
    "https://www.youtube.com@example.test/watch?v=aqz-KE-bpKQ",
  ]) expect(isVideoLink(link), link).toBe(false);
});
