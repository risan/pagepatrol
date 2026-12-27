import { execFileSync } from "node:child_process";
import { existsSync, mkdirSync, mkdtempSync, readdirSync, readFileSync, rmSync, writeFileSync } from "node:fs";
import { tmpdir } from "node:os";
import { join } from "node:path";
import { afterEach, beforeEach, expect, it, vi } from "vitest";
import { publishMaps, uploadMaps } from "../upload-maps.mjs";

const TOKEN = "ooops_" + "a".repeat(64);
const map = { version: 3, sources: ["src/a.ts"], names: [], mappings: "AAAA" };
let dist: string;

function write(name: string, content: object | string = map) {
  mkdirSync(join(dist, name, ".."), { recursive: true });
  writeFileSync(join(dist, name), typeof content === "string" ? content : JSON.stringify(content));
}

/** Answers with these status codes, and then always with the last one. */
function server(...statuses: number[]) {
  return vi.fn(async (_url: unknown, _init?: RequestInit) => {
    const status = statuses.length > 1 ? statuses.shift()! : statuses[0]!;

    return status === 0 ? Promise.reject(new Error("down")) : new Response(JSON.stringify({ ok: status === 200 }), { status });
  });
}

const sent = (request: ReturnType<typeof server>) => request.mock.calls.map(([, init]) => JSON.parse(init!.body as string));

beforeEach(() => {
  dist = mkdtempSync(join(tmpdir(), "pagepatrol-maps-"));
});

afterEach(() => {
  vi.restoreAllMocks();
  rmSync(dist, { recursive: true, force: true });
});

it("sends each map without source code, under the path that a browser shows", async () => {
  write("_astro/Cart 1#a.js.map", { ...map, file: "Cart 1#a.js", sourcesContent: ["secret"], x_extra: 1 });
  write("sw.mjs.map");
  write("style.css.map");

  const request = server(200);

  expect(await uploadMaps(TOKEN, "abc", dist, "/shop/", { request })).toBe(2);
  expect(sent(request)).toEqual([
    { release: "abc", asset: "/shop/_astro/Cart%201%23a.js", map: { ...map, file: "Cart 1#a.js" } },
    { release: "abc", asset: "/shop/sw.mjs", map },
  ]);
  expect(request.mock.calls[0]![0]).toBe("/api/source-maps");
  expect(request.mock.calls[0]![1]).toMatchObject({
    method: "PUT",
    redirect: "manual",
    headers: { Authorization: `Bearer ${TOKEN}` },
  });
});

it("goes on after one bad map, and says at the end what is missing", async () => {
  write("a.js.map", "not json");
  write("b.js.map");
  write("c.js.map");

  const request = server(413, 200);

  await expect(uploadMaps(TOKEN, "abc", dist, "/", { request })).rejects.toThrow(
    "1 of 3 source maps are stored (invalid source map; HTTP 413).",
  );
});

it.each([
  ["a server error", [503, 0, 200, 200], 4, null],
  ["a server that is down", [0], 3, "no answer from the server"],
  ["a refused token", [401], 1, "HTTP 401"],
  ["a full store", [429], 1, "HTTP 429"],
  ["a login page", [302], 1, "HTTP 302"],
])("handles %s", async (_name, statuses, requests, problem) => {
  write("a.js.map");
  write("b.js.map");

  const request = server(...statuses);
  const upload = uploadMaps(TOKEN, "abc", dist, "/", { request, retryDelay: 0 });

  await (problem ? expect(upload).rejects.toThrow(`0 of 2 source maps are stored (${problem}).`) : upload);
  expect(request).toHaveBeenCalledTimes(requests);
});

it("ends at the time limit, also in the middle of a pause", async () => {
  write("a.js.map");

  const upload = uploadMaps(TOKEN, "abc", dist, "/", { request: server(503), retryDelay: 60_000, timeLimit: 100 });

  await expect(upload).rejects.toThrow("(time limit)");
});

it("refuses a wrong token without showing it, and a build without maps", async () => {
  const request = server(200);

  await expect(uploadMaps("secret", "abc", dist, "/", { request })).rejects.toThrow(/^(?!.*secret).*malformed/);
  await expect(uploadMaps(TOKEN, "abc", dist, "/", { request })).rejects.toThrow("No source maps");
  expect(request).not.toHaveBeenCalled();
});

it("uploads only from a build of main, and deletes the maps in every build", async () => {
  const main = { WORKERS_CI: "1", WORKERS_CI_BRANCH: "main", WORKERS_CI_COMMIT_SHA: "0123456789", PAGEPATROL_UPLOAD_TOKEN: TOKEN };
  const warn = vi.spyOn(console, "warn").mockImplementation(() => {});

  vi.spyOn(console, "log").mockImplementation(() => {});

  for (const [env, status, uploads] of [
    [main, 200, 1],
    [main, 401, 1],
    [{ ...main, WORKERS_CI_BRANCH: "test" }, 200, 0],
    [{}, 200, 0],
  ] as const) {
    write("js/a.js.map");
    write("js/a.js.map.gz", "x");
    write("js/a.js", "x");

    const request = server(status);

    await publishMaps(dist, { env, request });
    expect(request).toHaveBeenCalledTimes(uploads);
    expect(readdirSync(join(dist, "js"))).toEqual(["a.js"]);

    if (uploads) {
      expect(sent(request)[0].release).toBe("0123456");
    }
  }

  expect(warn).toHaveBeenCalledOnce();
  expect(warn.mock.calls[0]![0]).not.toContain(TOKEN);
});

it("exports a client that works on its own and sends to the given server", async () => {
  const run = (...args: string[]) => execFileSync("node", ["export.mjs", ...args], { stdio: "pipe" });
  const target = join(dist, "vendor");

  expect(() => run("https://stats.example.com/path", target)).toThrow("Usage");
  run("https://stats.example.com", target);

  expect(existsSync(join(target, "LICENSE"))).toBe(true);
  expect(readFileSync(join(target, "index.js"), "utf8")).toContain("export function init");

  const uploader = await import(join(target, "upload-maps.mjs"));
  const request = server(200);

  write("a.js.map");
  await uploader.uploadMaps(TOKEN, "abc", dist, "/", { request });
  expect(request.mock.calls[0]![0]).toBe("https://stats.example.com/api/source-maps");
}, 60_000);
