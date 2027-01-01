import { describe, expect, it } from "vitest";
import type { Job } from "./downloads";
import { follow, overall } from "./news";

const job = (id: string, status: Job["status"], more: Partial<Job> = {}): Job =>
  ({ id, title: `Video ${id}`, outputDir: "D:\\", createdAt: "2027-01-01T00:00:00Z", current: true, status, ...more });

/** Goes through the states of the queue one after another and collects what was told. */
function told(...states: Job[][]) {
  let batch: Job[] = [];
  return states.slice(1).flatMap((now, i) => {
    const step = follow(batch, states[i], now);
    batch = step.batch;
    return step.news ? [`${step.news.title}: ${step.news.text}`] : [];
  });
}

describe("follow", () => {
  it("tells how a single download ended", () => {
    expect(told([job("a", "downloading")], [job("a", "processing")], [job("a", "completed")])).toEqual(["Stiahnuté: Video a"]);
    expect(told([job("a", "retrying")], [job("a", "failed")])).toEqual(["Sťahovanie zlyhalo: Video a"]);
    expect(told([job("a", "starting")], [job("a", "completed", { alreadyThere: true })])).toEqual(["Video už v priečinku je: Video a"]);
  });

  it("tells about a queue once, when all of it is done", () => {
    expect(told(
      [job("a", "downloading"), job("b", "queued")],
      [job("a", "completed"), job("b", "downloading")],
      [job("a", "completed"), job("b", "completed")],
      [job("a", "completed"), job("b", "completed"), job("c", "downloading")],
      [job("a", "completed"), job("b", "completed"), job("c", "completed")],
    )).toEqual(["Sťahovanie je dokončené: Hotové: 2", "Stiahnuté: Video c"]);
  });

  it("tells about a failure at once and counts it at the end", () => {
    expect(told(
      [job("a", "downloading"), job("b", "downloading")],
      [job("a", "failed"), job("b", "downloading")],
      [job("a", "failed"), job("b", "completed")],
    )).toEqual(["Sťahovanie zlyhalo: Video a", "Sťahovanie je dokončené: Hotové: 1, zlyhalo: 1"]);
  });

  it("does not tell about every failure of a long queue", () => {
    expect(told(
      [job("a", "downloading"), job("b", "queued"), job("c", "queued")],
      [job("a", "failed"), job("b", "downloading"), job("c", "queued")],
      [job("a", "failed"), job("b", "failed"), job("c", "downloading")],
      [job("a", "failed"), job("b", "failed"), job("c", "completed")],
    )).toEqual(["Sťahovanie zlyhalo: Video a", "Sťahovanie je dokončené: Hotové: 1, zlyhalo: 2"]);
  });

  it("keeps quiet about what was cancelled and about the history", () => {
    expect(told([job("old", "completed"), job("a", "downloading")], [job("old", "completed"), job("a", "cancelled")])).toEqual([]);
    expect(told([job("old", "interrupted")], [job("old", "interrupted")])).toEqual([]);
  });
});

it("counts the progress of the whole queue", () => {
  expect(overall([], [job("old", "completed")])).toBe(null);
  expect(overall([], [job("a", "downloading", { percent: 50 }), job("b", "queued")])).toBe(25);
  expect(overall([job("x", "completed")], [job("x", "completed"), job("a", "downloading", { percent: 50 })])).toBe(75);
});
