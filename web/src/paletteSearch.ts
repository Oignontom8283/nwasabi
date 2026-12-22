// The command palette search: tolerant (scattered letters accepted if they follow each other closely) and ranked, the
// best match first. Without accents or case. An empty field keeps all commands in the list order.
import fuzzysort from "fuzzysort";

const plain = (s: string) => s.normalize("NFD").replace(/\p{M}/gu, "").toLowerCase();

export function searchCommands<T extends { label: string }>(commands: readonly T[], query: string): T[] {
  const q = plain(query).replace(/\s+/g, "");
  if (!q) return [...commands];
  const items = commands.map((command) => ({ text: plain(command.label), command }));
  return fuzzysort.go(q, items, { key: "text", limit: 0 }).map((r) => r.obj.command);
}
