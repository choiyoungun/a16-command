import { useRef, useState } from "react";

// Keep hardware writes ordered. Only the newest request owns the status badge.
export function useLive() {
  const [status, setStatus] = useState<"synced" | "error" | "pending" | null>(null);
  const serial = useRef(Promise.resolve());
  const timer = useRef(0);
  const sequence = useRef(0);
  function send(write: () => Promise<unknown>, picker = false) {
    const token = ++sequence.current;
    setStatus("pending");
    clearTimeout(timer.current);
    const run = () => {
      serial.current = serial.current.then(async () => {
        if (token !== sequence.current) return;
        try {
          await write();
          if (token === sequence.current) setStatus("synced");
        } catch {
          if (token === sequence.current) setStatus("error");
        }
      });
    };
    if (picker) timer.current = window.setTimeout(run, 120);
    else run();
  }
  return { send, status };
}
