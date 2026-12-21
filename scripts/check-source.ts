#!/usr/bin/env bun
// Source checks that rustc, clippy and rustfmt cannot express:
//
// 1. The layer direction inside the editor crate, bottom to top:
//    `model`, `editing`, `layout`, `input`, `plugin`, `view`. `view` goes
//    through `Editor` instead of naming `Document`.
// 2. Every inherent `impl` holds one visibility group, in the order
//    constructor, pub, pub(crate), pub(super), private, alphabetical inside.
//
// Run with `bun run check`.

import { readdirSync, readFileSync } from "node:fs";
import { join, relative } from "node:path";

const repo = join(import.meta.dir, "..");
// Every crate: the editor, the block plugins and the app.
const src = join(repo, "crates");

const problems: string[] = [];

function sources(dir: string, out: string[] = []): string[] {
  for (const entry of readdirSync(dir, { withFileTypes: true })) {
    const path = join(dir, entry.name);
    if (entry.isDirectory()) sources(path, out);
    else if (entry.name.endsWith(".rs")) out.push(path);
  }
  return out;
}

const name = (path: string) => relative(repo, path).replaceAll("\\", "/");

const files = sources(src).map((path) => ({
  path,
  name: name(path),
  text: readFileSync(path, "utf8"),
}));

// The layer rules apply to the code that ships. A test module has to build the
// fixtures of the layer it tests, so it may name anything.
function withoutTests(text: string): string {
  const kept: string[] = [];
  let skipping = false;
  let depth = 0;

  for (const line of text.split("\n")) {
    if (!skipping) {
      if (line.trim().startsWith("#[cfg(test)]")) {
        skipping = true;
        depth = 0;
        continue;
      }
      kept.push(line);
      continue;
    }

    depth += [...line].filter((character) => character === "{").length;
    depth -= [...line].filter((character) => character === "}").length;
    if (depth <= 0 && line.includes("}")) skipping = false;
  }

  return kept.join("\n");
}

// 1. Layer direction.
type Layer = "model" | "editing" | "layout" | "input" | "plugin" | "view";

const layerPattern = /(?:^|\/)editor\/src\/(model|editing|layout|input|plugin|view)(?:\/|\.rs$)/;

const forbidden: Record<Layer, string[]> = {
  model: ["crate::editing", "crate::layout", "crate::input", "crate::plugin", "crate::view"],
  editing: ["crate::layout", "crate::input", "crate::plugin", "crate::view"],
  layout: ["crate::input", "crate::plugin", "crate::view"],
  input: ["crate::plugin", "crate::view"],
  plugin: ["crate::view"],
  view: [],
};

for (const file of files) {
  const layer = layerPattern.exec(file.name)?.[1] as Layer | undefined;
  if (!layer) continue;

  const production = withoutTests(file.text);

  for (const needle of forbidden[layer]) {
    if (production.includes(needle)) {
      problems.push(`${file.name}: ${layer} must not name \`${needle}\``);
    }
  }

  if (layer === "view") {
    const words = production.split(/[^A-Za-z0-9_]/);
    if (words.includes("Document")) {
      problems.push(`${file.name}: view goes through Editor, never through Document`);
    }
  }

  if ((layer === "input" || layer === "layout") && production.includes(".doc(")) {
    problems.push(`${file.name}: ${layer} goes through \`Editor\`, never through \`Document\``);
  }
}

// 2. Shape of every inherent `impl` block.
const method = /^ {4}(pub(?:\((?:crate|super)\))? )?(?:const )?fn (\w+)/;

function groupOf(visibility: string | undefined, methodName: string): number {
  const isConstructor =
    methodName === "new" ||
    methodName === "default" ||
    methodName.startsWith("from_") ||
    methodName.startsWith("with_");
  if (isConstructor) return 0;
  if (visibility === "pub ") return 1;
  if (visibility === "pub(crate) ") return 2;
  if (visibility === "pub(super) ") return 3;
  return 4;
}

const groupNames = ["Constructor", "Public", "Crate", "Super", "Private"];

for (const file of files) {
  const lines = file.text.split("\n");
  let inside = false;
  let depth = 0;
  let kind = "";
  let block: { group: number; name: string }[] = [];
  let previous: { kind: string; group: number } | undefined;

  const finish = () => {
    if (block.length === 0) return;
    const group = block[0].group;
    for (const [index, item] of block.entries()) {
      if (item.group !== group) {
        problems.push(
          `${file.name}: \`${kind}\` mixes ${groupNames[group]} and ${groupNames[item.group]} methods in one impl block`,
        );
      }
      if (index > 0 && block[index - 1].name >= item.name) {
        problems.push(
          `${file.name}: \`${kind}\`: \`${item.name}\` must come before \`${block[index - 1].name}\``,
        );
      }
    }
    if (previous && previous.kind === kind && group <= previous.group) {
      problems.push(
        `${file.name}: \`${kind}\` ${groupNames[group]} block must come after ${groupNames[previous.group]}`,
      );
    }
    previous = { kind, group };
  };

  for (const line of lines) {
    if (!inside) {
      const inherent =
        line.startsWith("impl ") && line.trimEnd().endsWith("{") && !line.includes(" for ");
      if (!inherent) continue;
      inside = true;
      depth = 1;
      kind = line.slice("impl ".length).trimEnd().slice(0, -1).trim();
      block = [];
      continue;
    }

    const match = method.exec(line);
    if (match) block.push({ group: groupOf(match[1], match[2]), name: match[2] });

    depth += [...line].filter((character) => character === "{").length;
    depth -= [...line].filter((character) => character === "}").length;

    if (depth <= 0) {
      finish();
      inside = false;
    }
  }
}

if (problems.length > 0) {
  console.error(problems.join("\n"));
  process.exit(1);
}

console.log(`source checks passed (${files.length} files)`);
