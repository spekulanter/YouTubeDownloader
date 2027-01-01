import { describe, expect, it } from "vitest";
import {
  fromHistory, isInQueue, newJob, nextToStart, queueOrder, reduceJobs, toHistory, type Job, type JobAction,
} from "./downloads";
import type { DownloadRequest } from "./types";

const at = "2027-01-01T12:00:00.000Z";

function request(id: string, values: Partial<DownloadRequest> = {}): DownloadRequest {
  return {
    id, url: `https://www.youtube.com/watch?v=${id}`, outputDir: "D:\\Videá", mode: "video", quality: "1080",
    container: "mp4", audioFormat: "mp3", codec: "auto", subtitles: false, autoSubtitles: false,
    subtitleLanguages: "sk.*,en.*", thumbnail: true, cookiesFromBrowser: "none", ...values,
  };
}
const job = (id: string, values: Partial<Job> = {}, asked: Partial<DownloadRequest> = {}): Job =>
  ({ ...newJob(request(id, asked), { title: `Video ${id}` }, at), ...values });
const after = (jobs: Job[], ...actions: JobAction[]) => actions.reduce(reduceJobs, jobs);
const ids = (jobs: { id: string }[]) => jobs.map((one) => one.id);

describe("the queue", () => {
  it("starts waiting jobs in their order and never more than allowed", () => {
    const jobs = [job("a", { status: "downloading" }), job("b"), job("c"), job("d")];
    expect(ids(nextToStart(jobs, 1))).toEqual([]);
    expect(ids(nextToStart(jobs, 2))).toEqual(["b"]);
    expect(ids(nextToStart(jobs, 3))).toEqual(["b", "c"]);
  });

  it("goes on with the next one whichever way the last one ended", () => {
    for (const status of ["completed", "failed", "cancelled"] as const) {
      const jobs = after([job("a", { status: "processing" }), job("b")], { type: "progress", payload: { id: "a", status } });
      expect(ids(nextToStart(jobs, 1))).toEqual(["b"]);
    }
  });

  it("does not download one video into one folder twice at the same time", () => {
    const url = "https://www.youtube.com/watch?v=same";
    const jobs = [
      job("a", { status: "downloading" }, { url }),
      job("b", {}, { url, quality: "720", outputDir: "d:\\videá" }),
      job("c", {}, { url, outputDir: "D:\\Iné" }),
    ];
    expect(ids(nextToStart(jobs, 3))).toEqual(["c"]);
    expect(ids(nextToStart(after(jobs, { type: "progress", payload: { id: "a", status: "completed" } }), 3))).toEqual(["b", "c"]);
  });

  it("knows when exactly the same is waiting already", () => {
    const url = "https://www.youtube.com/watch?v=same";
    const jobs = [job("a", {}, { url })];
    expect(isInQueue(jobs, request("b", { url }))).toBe(true);
    expect(isInQueue(jobs, request("b", { url, quality: "720" }))).toBe(false);
    expect(isInQueue([job("a", { status: "completed" }, { url })], request("b", { url }))).toBe(false);
  });

  it("shows running, waiting and then finished jobs", () => {
    const jobs = [
      job("old", { status: "completed", current: false }), job("a", { status: "completed" }), job("b", { status: "failed" }),
      job("c", { status: "downloading" }), job("d"), job("e"),
    ];
    expect(ids(queueOrder(jobs))).toEqual(["c", "d", "e", "b", "a"]);
  });
});

describe("a job", () => {
  it("keeps the last known numbers when an event brings none", () => {
    const [one] = after([job("a"), job("b")],
      { type: "started", id: "a" },
      { type: "progress", payload: { id: "a", status: "downloading", percent: 40, speed: "4MiB/s", eta: "00:10" } },
      // Rust sends null for a value it does not have.
      { type: "progress", payload: JSON.parse('{"id":"a","status":"processing","percent":null,"speed":null,"eta":null}') });
    expect(one).toMatchObject({ status: "processing", percent: 40, speed: "4MiB/s", eta: "00:10" });
  });

  it("keeps its place while it is tried again, and knows which try it is", () => {
    const jobs = after([job("a", { status: "downloading", percent: 30 }), job("b")],
      { type: "progress", payload: JSON.parse('{"id":"a","status":"retrying","message":"403","attempt":"2/4","percent":null}') });
    expect(jobs[0]).toMatchObject({ status: "retrying", message: "403", attempt: "2/4", percent: 30 });
    expect(nextToStart(jobs, 1)).toEqual([]);
    const [one] = after(jobs, { type: "progress", payload: JSON.parse('{"id":"a","status":"downloading","percent":35,"attempt":null}') });
    expect(one.attempt).toBe("2/4");
    expect(fromHistory(JSON.stringify(toHistory(jobs)))[0]).toMatchObject({ status: "interrupted" });
  });

  it("ends at once when it only waits, and asks the backend when it runs", () => {
    const jobs = after([job("a", { status: "downloading" }), job("b")], { type: "cancelled", id: "a" }, { type: "cancelled", id: "b" });
    expect(jobs[0]).toMatchObject({ status: "downloading", cancelling: true });
    expect(jobs[1].status).toBe("cancelled");
  });

  it("is tried again under a new id, at the end, without its old trouble", () => {
    const jobs = after([job("a", { status: "failed", error: "403", current: false }), job("b")],
      { type: "retried", id: "a", newId: "a2", createdAt: at });
    expect(ids(jobs)).toEqual(["b", "a2"]);
    expect(jobs[1]).toMatchObject({ status: "queued", title: "Video a", current: true });
    expect(jobs[1].error).toBeUndefined();
    expect(jobs[1].request?.id).toBe("a2");
    expect(after(jobs, { type: "retried", id: "b", newId: "b2", createdAt: at })).toEqual(jobs);
  });
});

describe("the history", () => {
  it("comes back with its newest first, without progress numbers", () => {
    const jobs = [job("a", { status: "completed", filePath: "D:\\Videá\\a.mp4", percent: 100, speed: "1MiB/s" }), job("b", { status: "failed", error: "x" })];
    const saved = toHistory(jobs);
    expect(ids(saved)).toEqual(["b", "a"]);
    expect(saved[1]).not.toHaveProperty("percent");
    const loaded = fromHistory(JSON.stringify(saved));
    expect(ids(loaded)).toEqual(["a", "b"]);
    expect(loaded[0]).toMatchObject({ filePath: "D:\\Videá\\a.mp4", current: false, request: { id: "a" } });
  });

  it("marks what was waiting or running as interrupted, and does not start it", () => {
    const saved = toHistory([job("a", { status: "processing" }), job("b"), job("c", { status: "completed" })]);
    const loaded = fromHistory(JSON.stringify(saved));
    expect(loaded.map((one) => one.status)).toEqual(["interrupted", "interrupted", "completed"]);
    expect(nextToStart(loaded, 3)).toEqual([]);
  });

  it("comes back to the queue when the backend still goes on with it", () => {
    const loaded = fromHistory(JSON.stringify(toHistory([job("a", { status: "downloading" }), job("b", { status: "completed" })])));
    const jobs = after(loaded, { type: "progress", payload: { id: "a", status: "downloading", percent: 60 } });
    expect(ids(queueOrder(jobs))).toEqual(["a"]);
    expect(jobs[0]).toMatchObject({ status: "downloading", percent: 60 });
  });

  it("remembers that the file was there before", () => {
    const jobs = after([job("a", { status: "starting" })], { type: "progress", payload: { id: "a", status: "completed", filePath: "D:\\a 720p.mp4", alreadyThere: true } });
    expect(fromHistory(JSON.stringify(toHistory(jobs)))[0]).toMatchObject({ status: "completed", alreadyThere: true });
  });

  it("goes on with an interrupted one", () => {
    const loaded = fromHistory(JSON.stringify(toHistory([job("a", { status: "processing" }), job("b")])));
    const jobs = after(loaded, { type: "retried", id: "a", newId: "a2", createdAt: at }, { type: "retried", id: "b", newId: "b2", createdAt: at });
    expect(ids(nextToStart(jobs, 1))).toEqual(["a2"]);
    expect(ids(queueOrder(jobs))).toEqual(["a2", "b2"]);
  });

  it("reads items from before the queue and survives damaged ones", () => {
    const old = { id: "x", title: "Staré", outputDir: "D:\\", status: "downloading", createdAt: at };
    expect(fromHistory(JSON.stringify([old, null, 5, { id: 1 }]))).toMatchObject([{ id: "x", status: "interrupted" }]);
    for (const raw of [null, "{", "{}", "null"]) expect(fromHistory(raw)).toEqual([]);
  });

  it("keeps forty finished ones and never drops one that still waits", () => {
    const jobs = [job("waiting"), ...Array.from({ length: 60 }, (_, i) => job(`v${i}`, { status: "completed" }))];
    const saved = toHistory(jobs);
    expect(saved).toHaveLength(41);
    expect(saved[0].id).toBe("v59");
    expect(saved[40].id).toBe("waiting");
  });

  it("keeps a long interrupted playlist over several starts", () => {
    let jobs = Array.from({ length: 150 }, (_, i) => job(`v${i}`));
    for (let start = 0; start < 3; start += 1) jobs = fromHistory(JSON.stringify(toHistory(jobs)));
    expect(jobs.filter((one) => one.status === "interrupted")).toHaveLength(150);
  });

  it("is cleared without touching the queue", () => {
    const jobs = [job("old", { status: "completed", current: false }), job("a", { status: "downloading" }), job("b", { status: "completed" })];
    expect(ids(after(jobs, { type: "historyCleared" }))).toEqual(["a", "b"]);
    expect(ids(after(jobs, { type: "finishedHidden" }, { type: "historyCleared" }))).toEqual(["a"]);
  });
});
