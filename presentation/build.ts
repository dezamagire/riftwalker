// Builds the self-contained presentation: inlines JetBrains Mono (from the
// project's @fontsource dependency) into showcase.src.html.
//
//   bun presentation/build.ts
import { readFileSync, writeFileSync } from "node:fs";
import { join } from "node:path";

const here = import.meta.dir;
const fonts = join(here, "..", "node_modules", "@fontsource", "jetbrains-mono", "files");

const faces = [400, 500, 600]
	.map((weight) => {
		const data = readFileSync(join(fonts, `jetbrains-mono-latin-${weight}-normal.woff2`)).toString("base64");
		return `@font-face{font-family:"JetBrains Mono";font-weight:${weight};font-style:normal;src:url(data:font/woff2;base64,${data}) format("woff2")}`;
	})
	.join("\n");

const source = readFileSync(join(here, "showcase.src.html"), "utf8");
writeFileSync(join(here, "riftwalker-showcase.html"), source.replace("/*FONTS*/", faces));
console.log("wrote presentation/riftwalker-showcase.html");
