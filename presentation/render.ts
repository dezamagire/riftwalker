// Renders the showcase to MP4: seeks the page to each frame time, grabs a
// screenshot over the DevTools protocol and pipes it to ffmpeg.
//
//   bun presentation/render.ts [--fps 30] [--out riftwalker-showcase.mp4]
//        [--frames 1.5,12,30]   (just save PNG stills at those seconds)
//
// Needs ffmpeg (FFMPEG env var, default C:/Users/zind/tools/ffmpeg) and a
// Chromium with remote debugging on CDP_PORT (default 9222). The Riftwalker
// dev app works:  WEBVIEW2_ADDITIONAL_BROWSER_ARGUMENTS=--remote-debugging-port=9222 bun run tauri dev
import { spawn } from "node:child_process";
import { existsSync } from "node:fs";
import { join } from "node:path";

const here = import.meta.dir;
const arg = (name: string, fallback: string) => {
	const i = process.argv.indexOf(`--${name}`);
	return i >= 0 ? process.argv[i + 1] : fallback;
};

const fps = Number(arg("fps", "30"));
const out = join(here, arg("out", "riftwalker-showcase.mp4"));
const stills = arg("frames", "");
const ffmpeg = process.env.FFMPEG ?? "C:/Users/zind/tools/ffmpeg/bin/ffmpeg.exe";
const port = Number(process.env.CDP_PORT ?? 9222);

const file = join(here, "riftwalker-showcase.html");
if (!existsSync(file)) throw new Error("run `bun presentation/build.ts` first");

// A fresh tab in the running browser, closed again at the end.
const created = (await (
	await fetch(`http://127.0.0.1:${port}/json/new?${encodeURI("file:///" + file.split("\\").join("/") + "?frames")}`, { method: "PUT" })
).json()) as { id: string; webSocketDebuggerUrl: string };

const ws = new WebSocket(created.webSocketDebuggerUrl);
await new Promise((r) => (ws.onopen = r));
let id = 0;
const waiting = new Map<number, (v: any) => void>();
ws.onmessage = (m) => {
	const msg = JSON.parse(String(m.data));
	if (msg.id && waiting.has(msg.id)) waiting.get(msg.id)!(msg);
};
const send = (method: string, params: any = {}, timeoutMs = 20000) =>
	new Promise<any>((resolve, reject) => {
		const n = ++id;
		const timer = setTimeout(() => reject(new Error(`${method} timed out`)), timeoutMs);
		waiting.set(n, (value) => {
			clearTimeout(timer);
			resolve(value);
		});
		ws.send(JSON.stringify({ id: n, method, params }));
	});

await send("Emulation.setDeviceMetricsOverride", { width: 1920, height: 1080, deviceScaleFactor: 1, mobile: false });
await send("Page.enable");
await send("Page.bringToFront");
// Keep the tab rendering even when it is not the visible one.
await send("Emulation.setFocusEmulationEnabled", { enabled: true });
await send("Page.setWebLifecycleState", { state: "active" }).catch(() => {});
await Bun.sleep(1500);
await send("Runtime.evaluate", { expression: "document.fonts.ready.then(() => 1)", awaitPromise: true });
const total = (await send("Runtime.evaluate", { expression: "window.riftwalker.total", returnByValue: true })).result.result.value as number;
const shot = async (t: number): Promise<Buffer> => {
	for (let attempt = 0; ; attempt++) {
		try {
			await send("Runtime.evaluate", { expression: `window.riftwalker.seek(${t})` });
			const r = await send("Page.captureScreenshot", { format: "png", captureBeyondViewport: false });
			return Buffer.from(r.result.data, "base64");
		} catch (error) {
			if (attempt >= 5) throw error;
			console.log(`retry at ${t.toFixed(2)}s: ${error}`);
			await send("Page.bringToFront").catch(() => {});
		}
	}
};

if (stills) {
	for (const s of stills.split(",")) {
		const t = Number(s);
		await Bun.write(join(here, `still-${t}.png`), await shot(t));
		console.log(`still-${t}.png`);
	}
} else {
	const frames = Math.round(total * fps);
	const enc = spawn(
		ffmpeg,
		["-y", "-f", "image2pipe", "-framerate", String(fps), "-i", "-", "-c:v", "libx264", "-preset", "slow", "-crf", "16", "-pix_fmt", "yuv420p", "-movflags", "+faststart", out],
		{ stdio: ["pipe", "ignore", "inherit"] },
	);
	for (let f = 0; f < frames; f++) {
		enc.stdin.write(await shot(f / fps));
		if (f % 60 === 0) console.log(`frame ${f}/${frames}`);
	}
	enc.stdin.end();
	await new Promise((r) => enc.on("close", r));
	console.log("wrote", out);
}

await fetch(`http://127.0.0.1:${port}/json/close/${created.id}`);
process.exit(0);
