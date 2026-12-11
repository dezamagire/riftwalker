// Builds the soundtrack from presentation/audio/*.mp3 and adds it to the
// silent video. Event times follow the scene timings in showcase.src.html
// (default durations: open 5, problem 7, reveal 8, features 24, tech 7, close 7).
//
//   bun presentation/mix.ts      (needs riftwalker-showcase-silent.mp4)
import { spawnSync } from "node:child_process";
import { existsSync, renameSync } from "node:fs";
import { join } from "node:path";

const here = import.meta.dir;
const ffmpeg = process.env.FFMPEG ?? "C:/Users/zind/tools/ffmpeg/bin/ffmpeg.exe";
const TOTAL = 58;

type Sound = "tick" | "key" | "whoosh" | "hit";
const events: [Sound, number, number][] = []; // [sound, seconds, gain]
const at = (sound: Sound, t: number, gain = 1) => events.push([sound, t, gain]);

// scene starts
const S = { open: 0, problem: 5, reveal: 12, features: 20, tech: 44, close: 51 };
const BEAT = 24 / 5;

// 1 open: the rift opens, the wordmark lands
at("whoosh", 0.35, 0.5);
at("hit", 1.2, 0.9);
// 2 problem: fragments appear, then collapse together
for (let i = 0; i < 5; i++) at("tick", S.problem + 0.7 + i * 0.45, 0.35);
at("whoosh", S.problem + 5.1, 0.6);
// 3 reveal: the bar drops in, pips move
at("whoosh", S.reveal + 0.25, 0.7);
at("tick", S.reveal + 5.7, 0.7);
at("tick", S.reveal + 7.1, 0.7);
// 4a workspaces: Win+1..4, each a key press and a slide
for (let i = 0; i < 4; i++) {
	at("key", S.features + 0.45 + i, 0.9);
	at("whoosh", S.features + 0.78 + i, 0.5);
	at("tick", S.features + 0.85 + i, 0.5);
}
// 4b launcher: Win+/, then typing "term"
at("key", S.features + BEAT + 0.3, 0.9);
at("tick", S.features + BEAT + 1.25, 0.6);
for (let i = 0; i < 4; i++) at("key", S.features + BEAT + 2.0 + i * 0.22, 0.7);
at("tick", S.features + BEAT + 3.4, 0.6);
// 4c status: one tick per popover, one on the Bluetooth switch
for (let i = 0; i < 5; i++) at("tick", S.features + 2 * BEAT + i * 0.96 + 0.05, 0.7);
at("tick", S.features + 2 * BEAT + 2 * 0.96 + 0.15, 0.9);
// 4d media, notifications, tray
at("tick", S.features + 3 * BEAT + 0.1, 0.7);
at("tick", S.features + 3 * BEAT + 1.9, 0.7);
at("tick", S.features + 3 * BEAT + 3.6, 0.7);
// 4e themes cycling, then the frame lands
for (let i = 0; i < 10; i++) at("tick", S.features + 4 * BEAT + 0.5 + i * 0.27, 0.35 + i * 0.03);
at("whoosh", S.features + 4 * BEAT + 3.3, 0.7);
at("hit", S.features + 4 * BEAT + 3.45, 0.5);
// 5 tech: the three words, then the lines
for (let i = 0; i < 3; i++) at("tick", S.tech + 0.45 + i * 0.35, 0.6);
for (let i = 0; i < 3; i++) at("tick", S.tech + 1.9 + i * 0.65, 0.5);
// 6 close: the logo reveal
at("whoosh", S.close + 0.1, 0.6);
at("hit", S.close + 0.25, 1);

// ---- filter graph ----
const inputs = ["bed", "tick", "key", "whoosh", "hit"];
const index = Object.fromEntries(inputs.map((n, i) => [n, i + 1])) as Record<string, number>; // 0 is the video
const fmt = "aformat=sample_rates=48000:channel_layouts=stereo";
const chains: string[] = [];
const labels: string[] = [];

// bed: trim to length, fade in and out, sit low under everything
chains.push(`[${index.bed}:a]${fmt},atrim=0:${TOTAL},afade=t=in:st=0:d=3,afade=t=out:st=${TOTAL - 4}:d=4,volume=0.42[bed]`);
labels.push("[bed]");

// The whoosh sample has ~0.27 s of silence before its swell and is mostly highs:
// trim the lead-in, roll off the top, soften the attack and the tail.
const prep: Partial<Record<Sound, string>> = {
	whoosh: "atrim=start=0.27,asetpts=PTS-STARTPTS,lowpass=f=3000:poles=2,highshelf=f=1500:g=-7,afade=t=in:d=0.05,afade=t=out:st=0.9:d=0.5,",
};
const shift: Partial<Record<Sound, number>> = { whoosh: -0.05 }; // land the swell with the motion
const trim: Partial<Record<Sound, number>> = { whoosh: 0.7 };

for (const name of ["tick", "key", "whoosh", "hit"] as const) {
	const mine = events.filter(([s]) => s === name);
	const outs = mine.map((_, i) => `[${name}${i}]`);
	chains.push(`[${index[name]}:a]${prep[name] ?? ""}${fmt},asplit=${mine.length}${outs.join("")}`);
	mine.forEach(([, t0, gain0], i) => {
		const t = Math.max(0, t0 + (shift[name] ?? 0));
		const gain = gain0 * (trim[name] ?? 1);
		const ms = Math.round(t * 1000);
		chains.push(`[${name}${i}]adelay=${ms}|${ms},volume=${(gain * 0.9).toFixed(2)}[${name}${i}d]`);
		labels.push(`[${name}${i}d]`);
	});
}
chains.push(`${labels.join("")}amix=inputs=${labels.length}:normalize=0:duration=longest,atrim=0:${TOTAL},alimiter=limit=0.8:level=0[mix]`);

const silent = join(here, "riftwalker-showcase-silent.mp4");
const out = join(here, "riftwalker-showcase.mp4");
if (!existsSync(silent)) renameSync(out, silent); // first run: keep the silent render

const args = ["-y", "-i", silent, ...inputs.flatMap((n) => ["-i", join(here, "audio", `${n}.mp3`)]), "-filter_complex", chains.join(";"), "-map", "0:v", "-map", "[mix]", "-c:v", "copy", "-c:a", "aac", "-b:a", "192k", "-t", String(TOTAL), "-movflags", "+faststart", out];
const result = spawnSync(ffmpeg, args, { stdio: ["ignore", "inherit", "inherit"] });
if (result.status !== 0) process.exit(result.status ?? 1);
console.log(`wrote ${out} with ${events.length} sound events`);
