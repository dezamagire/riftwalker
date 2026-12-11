// Downloads the CC0 sound previews used by the showcase from Freesound.
// Needs FREESOUND_API_KEY in presentation/.env (git-ignored). Previews are
// what an API key allows; the key is never printed.
//
//   bun presentation/fetch-audio.ts
import { mkdirSync, readFileSync } from "node:fs";
import { join } from "node:path";

const here = import.meta.dir;
const key = /^FREESOUND_API_KEY=(.+)$/m.exec(readFileSync(join(here, ".env"), "utf8"))?.[1]?.trim();
if (!key || key.includes("PASTE_YOUR_KEY")) throw new Error("put your key in presentation/.env");

// id -> role. All are CC0 (checked via the API below).
const SOUNDS: Record<number, string> = {
	532211: "bed",
	528561: "tick",
	766640: "key",
	701104: "whoosh",
	749465: "hit",
};

const dir = join(here, "audio");
mkdirSync(dir, { recursive: true });

for (const [id, role] of Object.entries(SOUNDS)) {
	const info = (await (await fetch(`https://freesound.org/apiv2/sounds/${id}/?fields=name,username,license,previews&token=${key}`)).json()) as any;
	if (!/publicdomain\/zero|creativecommons.org\/publicdomain/i.test(info.license)) throw new Error(`#${id} is not CC0: ${info.license}`);
	const bytes = new Uint8Array(await (await fetch(info.previews["preview-hq-mp3"])).arrayBuffer());
	await Bun.write(join(dir, `${role}.mp3`), bytes);
	console.log(`${role}.mp3  ${(bytes.length / 1024).toFixed(0)} KB  #${id} "${info.name}" by ${info.username}`);
}
