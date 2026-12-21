/** Membuang tanda kutip dari path hasil "Copy as path" di Windows. */
export function cleanPath(value: string): string {
  return value.trim().replace(/^"(.*)"$/, "$1").trim();
}

/** Nama berkas bawaan: `<judul>_<tahun-bulan-tanggal>.mp4`, aman untuk Windows. */
export function defaultFileName(title: string, now: Date): string {
  const safe = title
    .replace(/[\\/:*?"<>|]/g, " ")
    .replace(/\s+/g, " ")
    .trim()
    .replace(/[. ]+$/, "")
    .slice(0, 80);
  const pad = (value: number) => String(value).padStart(2, "0");
  const date = `${now.getFullYear()}-${pad(now.getMonth() + 1)}-${pad(now.getDate())}`;
  return `${safe || "video"}_${date}.mp4`;
}

/** Menggabung folder dan nama berkas dengan pemisah yang dipakai foldernya. */
export function joinPath(folder: string, name: string): string {
  const separator = folder.includes("\\") ? "\\" : "/";
  return `${folder.replace(/[\\/]+$/, "")}${separator}${name}`;
}

export function formatDuration(ms: number): string {
  const seconds = Math.round(ms / 1000);
  return `${Math.floor(seconds / 60)}:${String(seconds % 60).padStart(2, "0")}`;
}
