import { expect, it } from "vitest";
import { isVideoLink, playlistIn } from "./youtube";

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

it("tells a playlist from a video that is opened in one", () => {
  for (const link of [
    "https://www.youtube.com/playlist?list=PLabc", "https://music.youtube.com/playlist?list=OLAK5uy_abc&si=x",
    "https://www.youtube.com/@BlenderOfficial", "https://www.youtube.com/@BlenderOfficial/videos", "https://www.youtube.com/channel/UCabc",
  ]) expect(playlistIn(link), link).toBe("only");
  for (const link of ["https://www.youtube.com/watch?v=abc&list=PLabc&index=3", "https://youtu.be/abc?list=PLabc"]) expect(playlistIn(link), link).toBe("also");
  for (const link of [
    "https://www.youtube.com/watch?v=abc", "https://www.youtube.com/watch?v=abc&list=RDabc&start_radio=1", "https://www.youtube.com/playlist",
    "https://www.youtube.com/?list=PLabc", "https://example.test/playlist?list=PLabc", "",
  ]) expect(playlistIn(link), link).toBe(null);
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
