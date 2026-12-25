// node tests/page.mjs [folder for screenshots]   Clicks through the page. Needs Node 22 and Chromium (or CHROME=...). No packages.
import fs from "fs"; import os from "os"; import path from "path"; import { spawn } from "child_process"; import { fileURLToPath } from "url";
const here = path.dirname(fileURLToPath(import.meta.url)), shots = process.argv[2], dir = fs.mkdtempSync(path.join(os.homedir(), ".battery-test-")), port = 18017, sleep = (ms) => new Promise((r) => setTimeout(r, ms));
const server = spawn("python3", [path.join(here, "demo.py"), String(port)], { stdio: "inherit" });
const chrome = spawn(process.env.CHROME || "chromium", ["--headless", "--disable-gpu", "--remote-debugging-port=0", `--user-data-dir=${dir}`, "about:blank"], { stdio: ["ignore", "ignore", "pipe"] });
let failed = 0; const check = (name, ok, got) => { if (!ok) failed++; console.log(`${ok ? "ok  " : "FAIL"} ${name}${ok ? "" : `: ${JSON.stringify(got)}`}`); };
const root = await new Promise((r) => { let t = ""; chrome.stderr.on("data", (d) => { const m = (t += d).match(/ws:\/\/([^/]+)\//); if (m) r(m[1]); }); });
const page = (await (await fetch(`http://${root}/json`)).json()).find((x) => x.type === "page"), ws = new WebSocket(page.webSocketDebuggerUrl); await new Promise((r) => { ws.onopen = r; });
let n = 0; const wait = {}, errors = []; ws.onmessage = (m) => { const d = JSON.parse(m.data); if (d.method === "Runtime.exceptionThrown") errors.push(d.params.exceptionDetails.exception?.description ?? d.params.exceptionDetails.text); wait[d.id]?.(d.result ?? d); };
const cmd = (method, params = {}) => new Promise((r) => { wait[++n] = r; ws.send(JSON.stringify({ id: n, method, params })); });
const ev = async (e) => { const r = await cmd("Runtime.evaluate", { expression: e, awaitPromise: true, returnByValue: true }); if (r.exceptionDetails) throw new Error(`${e}: ${r.exceptionDetails.exception?.description}`); return r.result.value; };
const until = async (e) => { for (let i = 0; i < 80; i++) { if (await ev(e).catch(() => false)) return true; await sleep(100); } return false; };
const size = (width, height) => cmd("Emulation.setDeviceMetricsOverride", { width, height, deviceScaleFactor: 1, mobile: width < 600 });
const shot = async (name) => { if (shots) { await sleep(150); fs.writeFileSync(path.join(shots, `${name}.png`), Buffer.from((await cmd("Page.captureScreenshot")).data, "base64")); } };
const D = `document.querySelector("#dialog")`;
const click = (text, where = "document") => ev(`[...${where}.querySelectorAll("button")].find((b) => b.textContent.trim().startsWith(${JSON.stringify(text)})).click()`);
const fill = (label, value) => ev(`(() => { const i = [...${D}.querySelectorAll("label")].find((l) => l.textContent.startsWith(${JSON.stringify(label)})).querySelector("input,select"); i.value = ${JSON.stringify(String(value))}; i.dispatchEvent(new Event("input")); i.dispatchEvent(new Event("change")); })()`);
const save = async () => { await ev(`${D}.querySelector("form").requestSubmit()`); return until(`!${D}.open`); };
try {
  await cmd("Runtime.enable"); await size(1200, 800);
  for (let i = 0; i < 50; i++) { try { await fetch(`http://127.0.0.1:${port}/api/live`); break; } catch { await sleep(100); } }
  await cmd("Page.navigate", { url: `http://127.0.0.1:${port}/` });
  check("three slots ask which battery", await until(`document.querySelectorAll(".who.ask").length === 3`), await ev(`document.body.innerText`));

  await click("Batteries"); check("one tab at a time", (await ev(`[...document.querySelectorAll("[data-in]")].filter((x) => x.offsetHeight).map((x) => x.dataset.in).join()`)) === "batteries");
  await click("+ Add"); await fill("Vendor", "Acme"); await fill("Name", "Ready"); await fill("Capacity", 2100); await fill("Technology", "NiMH LSD"); await fill("How many", 3); await fill("Number on the first", 4602); await fill("Condition", "new");
  await shot("add"); check("three batteries of a new type", (await save()) && await until(`document.querySelectorAll("#batteries tr.go").length === 3`), await ev(`${D}.innerText`));
  await click("+ Add"); await fill("Number on the first", 4604); await ev(`${D}.querySelector("form").requestSubmit()`);
  check("a taken number is refused", await until(`${D}.querySelector(".bad").textContent.includes("taken")`)); await click("Cancel", D);

  await click("Charger"); await ev(`document.querySelectorAll(".who")[0].click()`); check("the picker offers all three", (await ev(`${D}.querySelectorAll(".pick button").length`)) === 3); await shot("pick");
  await click("4602", D); check("slot 1 has its battery", await until(`document.querySelectorAll(".who")[0].textContent.startsWith("4602  Acme Ready")`), await ev(`document.querySelector("#slots").innerText`));
  await ev(`document.querySelectorAll(".who")[1].click()`); await click("+ New", D); await fill("Type", "new"); await fill("Vendor", "Other"); await fill("Capacity", 1500); await fill("Technology", "Li-ion"); await fill("Number", 9);
  check("Li-ion warns already in the form", await ev(`!${D}.querySelector(".warnbox").hidden`)); check("a new battery straight from the slot", await save(), await ev(`${D}.innerText`));
  check("Li-ion in a slot is a loud warning", await until(`document.querySelectorAll(".slot.danger .warnbox.danger").length === 1`)); await shot("charger");

  await click("Batteries"); await ev(`[...document.querySelectorAll("#batteries tr.go")].find((r) => r.textContent.startsWith("4603")).click()`);
  await fill("Number", 12); await fill("Bought", "2026-12"); await fill("Note", "remote control"); await shot("edit"); await save();
  check("edited, with a new number", await until(`[...document.querySelectorAll("#batteries tr.go")].some((r) => r.textContent.startsWith("12") && r.textContent.includes("2026-12, remote control"))`), await ev(`document.querySelector("#batteries").innerText`)); await shot("batteries");
  check("new and used are told apart", await ev(`(() => { const c = [...document.querySelectorAll("#batteries tr.go")].map((r) => r.cells[6].textContent); return c.includes("1") && c.includes("1+"); })()`), await ev(`document.querySelector("#batteries").innerText`));
  await ev(`(() => { const f = document.querySelector("#find"); f.value = "acme 46"; f.oninput(); })()`); check("find", await until(`document.querySelectorAll("#batteries tr.go").length === 2`));
  await click("Types"); check("two types", (await ev(`document.querySelectorAll("#types tr.go").length`)) === 2); await shot("types");
  await click("History"); check("history", (await ev(`document.querySelectorAll("#history tr.go").length`)) === 3);
  await size(390, 800); await click("Charger"); await sleep(300); check("fits on a phone", await ev(`document.documentElement.scrollWidth <= 390`), await ev(`document.documentElement.scrollWidth`)); await shot("phone");
  check("no script errors", !errors.length, errors);
} catch (e) { failed++; console.log("FAIL", e.message); } finally { server.kill(); chrome.kill(); await sleep(500); fs.rmSync(dir, { recursive: true, force: true }); }
console.log(failed ? `${failed} failed` : "all passed"); process.exit(failed ? 1 : 0);
