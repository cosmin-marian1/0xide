import { Command, Moon, Sun } from "lucide-react";

interface MenuBarProps {
  theme: "dark" | "light";
  dirty: boolean;
  onToggleTheme: () => void;
  onOpenPalette: () => void;
  onOpenShortcuts: () => void;
  onAction: (action: string) => void;
}

export function MenuBar({
  theme,
  dirty,
  onToggleTheme,
  onOpenPalette,
  onOpenShortcuts,
  onAction,
}: MenuBarProps) {
  return (
    <header className="glass-panel flex h-9 shrink-0 items-center justify-between border-x-0 border-t-0 px-3 text-xs">
      <div className="flex items-center gap-3">
        <span className="flex items-center gap-1.5 font-semibold tracking-tight text-[var(--fg)]">
          0xide
          {dirty && (
            <span
              title="Proiect modificat"
              className="inline-block h-2 w-2 rounded-full bg-[var(--warn)]"
              aria-label="Proiect modificat"
            />
          )}
        </span>
        <nav className="flex items-center gap-1" aria-label="Meniu principal">
          <button className="daw-btn border-transparent bg-transparent" onClick={() => onAction("export")}>
            File
          </button>
          <button className="daw-btn border-transparent bg-transparent" onClick={() => onAction("undo")}>
            Edit
          </button>
          <button className="daw-btn border-transparent bg-transparent" onClick={() => onAction("add-track")}>
            Track
          </button>
          <button className="daw-btn border-transparent bg-transparent" onClick={() => onAction("toggle-bottom")}>
            View
          </button>
          <button className="daw-btn border-transparent bg-transparent" onClick={onOpenShortcuts}>
            Help
          </button>
        </nav>
      </div>

      <div className="flex items-center gap-2">
        <button
          className="daw-btn"
          onClick={onOpenPalette}
          title="Paletă de comenzi (Ctrl+K)"
        >
          <Command size={13} />
          <span className="font-mono-num text-[11px] text-[var(--fg-2)]">⌘K</span>
        </button>
        <button
          className="daw-btn"
          onClick={onToggleTheme}
          title={theme === "dark" ? "Comută la tema Light" : "Comută la tema Dark"}
          aria-label="Schimbă tema"
        >
          {theme === "dark" ? <Sun size={13} /> : <Moon size={13} />}
        </button>
      </div>
    </header>
  );
}
