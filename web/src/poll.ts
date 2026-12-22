import { getCurrentInstance, inject, onActivated, onDeactivated } from "vue";
import type { Ref } from "vue";

/**
 * Polls periodically (`task` is asynchronous: it talks to the Worker) without ever stacking two polls: if the previous one
 * is not finished, this turn is skipped. Returns the function that stops it.
 *
 * Called from a component, polling pauses when that component is hidden (a tab kept in memory by
 * `KeepAlive`) and resumes, with an immediate poll, when it comes back: a hidden tab does no work.
 */
export function poll(task: () => Promise<void> | void, ms: number): () => void {
  let busy = false;
  let paused = false;
  const owner = getCurrentInstance();
  // The side panel stays in memory when it is closed: it says whether it is open, and what it contains waits to be seen again.
  const panelOpen = owner ? inject<Ref<boolean> | null>("panelActive", null) : null;
  const run = async () => {
    if (busy || paused || (panelOpen && !panelOpen.value)) return;
    busy = true;
    try {
      await task();
    } finally {
      busy = false;
    }
  };
  if (owner) {
    onDeactivated(() => (paused = true), owner);
    onActivated(() => {
      paused = false;
      void run();
    }, owner);
  }
  void run();
  const timer = setInterval(run, ms);
  return () => clearInterval(timer);
}
