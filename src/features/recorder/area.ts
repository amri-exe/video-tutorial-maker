import type { Area, Monitor } from "./types";

/** Sisi terkecil area rekam, sama dengan AREA_MIN di Rust. */
export const AREA_MIN = 64;

export type AreaText = Record<keyof Area, string>;
export type AreaResult = { ok: true; area: Area } | { ok: false; fields: (keyof Area)[] };

const even = (value: number) => value - (value % 2);

/** Area berukuran `width`×`height` di tengah monitor, dipotong bila monitor lebih kecil. */
export function centeredArea(monitor: Pick<Monitor, "width" | "height">, width: number, height: number): Area {
  const w = even(Math.min(width, monitor.width));
  const h = even(Math.min(height, monitor.height));
  return { x: Math.floor((monitor.width - w) / 2), y: Math.floor((monitor.height - h) / 2), width: w, height: h };
}

export function areaToText(area: Area): AreaText {
  return { x: String(area.x), y: String(area.y), width: String(area.width), height: String(area.height) };
}

/** Membaca isian area. Ukuran dibulatkan ke angka genap, dan area harus muat di monitor. */
export function parseArea(text: AreaText, monitor: Pick<Monitor, "width" | "height">): AreaResult {
  const read = (key: keyof Area) => (/^\d+$/.test(text[key].trim()) ? Number(text[key].trim()) : null);
  const x = read("x");
  const y = read("y");
  const width = read("width");
  const height = read("height");

  const fields: (keyof Area)[] = [];
  if (x === null || x >= monitor.width) fields.push("x");
  if (y === null || y >= monitor.height) fields.push("y");
  if (width === null || even(width) < AREA_MIN || (x ?? 0) + even(width) > monitor.width) fields.push("width");
  if (height === null || even(height) < AREA_MIN || (y ?? 0) + even(height) > monitor.height) fields.push("height");
  if (fields.length > 0 || x === null || y === null || width === null || height === null) {
    return { ok: false, fields };
  }
  return { ok: true, area: { x, y, width: even(width), height: even(height) } };
}

/** Lama rekaman sebagai "mm:ss" (atau "j:mm:ss" bila lebih dari satu jam). */
export function formatDuration(ms: number): string {
  const total = Math.max(0, Math.floor(ms / 1000));
  const pad = (value: number) => String(value).padStart(2, "0");
  const hours = Math.floor(total / 3600);
  const rest = `${pad(Math.floor((total % 3600) / 60))}:${pad(total % 60)}`;
  return hours > 0 ? `${hours}:${rest}` : rest;
}
