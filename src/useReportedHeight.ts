import { invoke } from "@tauri-apps/api/core";
import { useEffect, useRef } from "react";

/**
 * Reports an element's rendered height to the core command that sizes its window.
 *
 * A frameless window has nothing to trim it to its contents: without this it is sized for the
 * tallest case it might ever hold and everything shorter leaves dead space. The core decides
 * which way the window grows and clamps it to the work area.
 */
export function useReportedHeight(command: string) {
  const shell = useRef<HTMLElement | null>(null);

  useEffect(() => {
    const element = shell.current;
    if (!element) return;
    let reported = 0;
    const report = () => {
      const height = Math.ceil(element.getBoundingClientRect().height);
      // Resizing the window re-runs the observer, so a report has to be worth making or
      // the two would trade single pixels back and forth forever.
      if (height <= 0 || Math.abs(height - reported) < 2) return;
      reported = height;
      void invoke(command, { height }).catch(() => {});
    };
    const observer = new ResizeObserver(report);
    observer.observe(element);
    report();
    return () => observer.disconnect();
  }, [command]);

  return shell;
}
