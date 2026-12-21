import { useEffect, useState } from "react";

import { recorderBackend } from "./backend";
import { idleStatus, type RecorderStatus } from "./types";

/** Status perekam yang selalu mengikuti mesin Rust (termasuk Stop lewat F10). */
export function useRecorderStatus(): RecorderStatus {
  const [status, setStatus] = useState<RecorderStatus>(idleStatus);

  useEffect(() => {
    let active = true;
    let unlisten: (() => void) | undefined;
    void recorderBackend
      .onStatus((next) => active && setStatus(next))
      .then((stop) => {
        if (active) unlisten = stop;
        else stop();
      });
    void recorderBackend
      .status()
      .then((current) => active && setStatus(current))
      .catch(() => undefined);
    return () => {
      active = false;
      unlisten?.();
    };
  }, []);

  return status;
}

/** Milidetik sejak `startedAtMs`, diperbarui beberapa kali per detik. */
export function useElapsed(startedAtMs: number | null): number {
  const [now, setNow] = useState(() => Date.now());

  useEffect(() => {
    if (startedAtMs === null) return;
    const timer = setInterval(() => setNow(Date.now()), 250);
    return () => clearInterval(timer);
  }, [startedAtMs]);

  return startedAtMs === null ? 0 : Math.max(0, now - startedAtMs);
}
