// Writes the built client and the uploader of source maps into an app, so that its build needs nothing from here.
import { execFileSync } from "node:child_process";
import { copyFileSync, mkdirSync, readFileSync, writeFileSync } from "node:fs";
import { join, resolve } from "node:path";

const [address, directory] = process.argv.slice(2);

if (!URL.canParse(address) || new URL(address).origin !== address || !directory) {
  console.error("Usage: npm run export -- https://stats.example.com /path/to/app/src/vendor/pagepatrol");
  process.exit(1);
}

const here = import.meta.dirname;
// npm runs this in its own folder, not in the one where the command was typed.
const target = resolve(process.env.INIT_CWD ?? ".", directory);

mkdirSync(target, { recursive: true });
execFileSync(join(here, "node_modules/.bin/tsc"), ["-p", "tsconfig.build.json", "--outDir", target], {
  cwd: here,
  stdio: "inherit",
});

const uploader = readFileSync(join(here, "upload-maps.mjs"), "utf8");

writeFileSync(join(target, "upload-maps.mjs"), uploader.replace('const ORIGIN = "";', `const ORIGIN = "${address}";`));
copyFileSync(join(here, "upload-maps.d.mts"), join(target, "upload-maps.d.mts"));
copyFileSync(join(here, "../LICENSE"), join(target, "LICENSE"));
console.log(`Wrote the client to ${target}. Commit this folder with your app.`);
