import { expect, it } from "vitest";
import { noteLines } from "./notes";

it("reads the notes of a release as plain lines", () => {
  const notes = "### Nové\r\n\r\n- **Fronta** viacerých\r\n  sťahovaní\n- [Odkaz](https://example.test) a `kód`\n\nVeta.\n\n---\n**Inštalácia:** len pre GitHub";
  expect(noteLines(notes)).toEqual([
    { kind: "head", text: "Nové" },
    { kind: "item", text: "Fronta viacerých sťahovaní" },
    { kind: "item", text: "Odkaz a kód" },
    { kind: "text", text: "Veta." },
  ]);
  expect(noteLines("")).toEqual([]);
});
