import { useEffect, useState } from "react";

import { pilotBackend } from "./backend";
import type { PilotStatus } from "./types";

/** Keadaan pilot terbaru: diambil sekali saat dibuka, lalu mengikuti event. */
export function usePilotStatus(): PilotStatus | null {
  const [status, setStatus] = useState<PilotStatus | null>(null);

  useEffect(() => {
    let cancelled = false;
    const unsubscribe = pilotBackend.onStatus((next) => !cancelled && setStatus(next));
    void pilotBackend
      .status()
      .then((current) => !cancelled && setStatus((known) => known ?? current))
      .catch(() => undefined);
    return () => {
      cancelled = true;
      unsubscribe();
    };
  }, []);

  return status;
}
