import { describe, expect, it } from "vitest";

import en from "./en.json";
import id from "./id.json";

function keys(value: unknown, prefix = ""): string[] {
  if (typeof value !== "object" || value === null) return [prefix];
  return Object.entries(value).flatMap(([key, child]) => keys(child, prefix ? `${prefix}.${key}` : key));
}

function placeholders(text: string): string[] {
  return [...text.matchAll(/{{(\w+)}}/g)].map((match) => match[1] ?? "").sort();
}

function lookup(source: unknown, path: string): string {
  let node = source;
  for (const part of path.split(".")) node = (node as Record<string, unknown>)[part];
  return String(node);
}

describe("terjemahan", () => {
  it("id.json dan en.json punya kunci yang sama", () => {
    expect(keys(en).sort()).toEqual(keys(id).sort());
  });

  it("tidak ada teks kosong, dan placeholder sama di dua bahasa", () => {
    for (const key of keys(id)) {
      expect(lookup(id, key).trim(), key).not.toBe("");
      expect(lookup(en, key).trim(), key).not.toBe("");
      expect(placeholders(lookup(en, key)), key).toEqual(placeholders(lookup(id, key)));
    }
  });
});
