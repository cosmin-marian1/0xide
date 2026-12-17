import { Search } from "lucide-react";
import { useMemo, useState } from "react";

export interface PaletteCommand {
  id: string;
  label: string;
  shortcut?: string;
  run: () => void;
}

interface CommandPaletteProps {
  open: boolean;
  commands: PaletteCommand[];
  onClose: () => void;
}

export function CommandPalette({ open, commands, onClose }: CommandPaletteProps) {
  const [query, setQuery] = useState("");

  const filtered = useMemo(() => {
    const q = query.trim().toLowerCase();
    if (!q) return commands;
    return commands.filter((c) => c.label.toLowerCase().includes(q));
  }, [commands, query]);

  if (!open) return null;

  return (
    <div
      className="fixed inset-0 z-50 flex items-start justify-center bg-black/50 pt-20"
      onClick={onClose}
    >
      <div
        className="glass-panel flex w-full max-w-md flex-col gap-2 rounded-md p-3 text-xs"
        onClick={(e) => e.stopPropagation()}
        role="dialog"
        aria-label="Paletă de comenzi"
      >
        <div className="relative">
          <Search
            size={13}
            className="pointer-events-none absolute left-2.5 top-1/2 -translate-y-1/2 text-[var(--fg-2)]"
          />
          <input
            autoFocus
            type="text"
            value={query}
            onChange={(e) => setQuery(e.target.value)}
            placeholder="Caută o comandă..."
            className="daw-input w-full pl-8"
          />
        </div>
        <ul className="m-0 flex max-h-64 list-none flex-col gap-1 overflow-y-auto p-0">
          {filtered.map((cmd) => (
            <li key={cmd.id}>
              <button
                className="flex w-full items-center justify-between rounded px-2.5 py-1.5 text-left text-[var(--fg)] hover:bg-[var(--acc-soft)]"
                onClick={() => {
                  cmd.run();
                  setQuery("");
                  onClose();
                }}
              >
                <span>{cmd.label}</span>
                {cmd.shortcut && (
                  <kbd className="font-mono-num text-[11px] text-[var(--fg-2)]">
                    {cmd.shortcut}
                  </kbd>
                )}
              </button>
            </li>
          ))}
          {filtered.length === 0 && (
            <li className="py-3 text-center text-[var(--fg-2)]">Nicio comandă găsită</li>
          )}
        </ul>
      </div>
    </div>
  );
}
