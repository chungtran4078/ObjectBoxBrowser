import { expect, test } from "vitest";
import { due, isNewer, latestVersion, NEVER, offered } from "../updates";

const DAY = 86_400_000;
const answer = (body: unknown, status = 200) => async () => new Response(JSON.stringify(body), { status });

test("versions are compared as numbers, not as text", () => {
  expect(isNewer("0.1.2", "0.1.1")).toBe(true);
  expect(isNewer("0.1.10", "0.1.9")).toBe(true);
  expect(isNewer("1.0.0", "0.9.9")).toBe(true);
  expect(isNewer("0.1.1", "0.1.1")).toBe(false);
  // The app can be newer than the last release, while a new one is still a draft.
  expect(isNewer("0.1.0", "0.1.1")).toBe(false);
  expect(isNewer("0.9.9", "1.0.0")).toBe(false);
  for (const unknown of ["", "next", "1.2"]) expect(isNewer(unknown, "0.1.1")).toBe(false);
});

test("asks at most once a day, and never when switched off", () => {
  const now = 1_800_000_000_000;
  expect(due(NEVER, now)).toBe(true);
  expect(due({ ...NEVER, at: now - DAY + 1 }, now)).toBe(false);
  expect(due({ ...NEVER, at: now - DAY }, now)).toBe(true);
  // The clock was wrong once. Waiting for that time could take years.
  expect(due({ ...NEVER, at: now + DAY }, now)).toBe(true);
  expect(due({ ...NEVER, on: false }, now)).toBe(false);
});

test("a version is offered until it is installed or closed", () => {
  const found = { ...NEVER, latest: "0.1.2" };
  expect(offered(found, "0.1.1")).toBe("0.1.2");
  expect(offered(found, "0.1.2")).toBeNull();
  expect(offered({ ...found, closed: "0.1.2" }, "0.1.1")).toBeNull();
  // Closing one version does not hide the next.
  expect(offered({ ...found, latest: "0.1.3", closed: "0.1.2" }, "0.1.1")).toBe("0.1.3");
  expect(offered({ ...found, on: false }, "0.1.1")).toBeNull();
  expect(offered(NEVER, "0.1.1")).toBeNull();
});

test("reads the version from the answer of GitHub", async () => {
  expect(await latestVersion(answer({ tag_name: "v0.1.2" }))).toBe("0.1.2");
});

test("anything else is a failure", async () => {
  await expect(latestVersion(answer({ message: "rate limit" }, 403))).rejects.toThrow();
  await expect(latestVersion(answer({ tag_name: "<b>v1.0.0" }))).rejects.toThrow();
  await expect(latestVersion(answer({}))).rejects.toThrow();
  await expect(latestVersion(answer(null))).rejects.toThrow();
  await expect(latestVersion(() => Promise.reject(new TypeError("offline")))).rejects.toThrow("offline");
});
