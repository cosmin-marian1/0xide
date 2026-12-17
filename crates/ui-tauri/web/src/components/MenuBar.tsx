import { Command, Moon, PanelLeft, Sparkles, Sun } from "lucide-react";
import { useState } from "react";

interface MenuBarProps {
  theme: "dark" | "light";
  dirty: boolean;
  browserOpen: boolean;
  aiOpen: boolean;
  onToggleBrowser: () => void;
  onToggleAi: () => void;
  onToggleTheme: () => void;
  onOpenPalette: () => void;
  onOpenShortcuts: () => void;
  onAction: (action: string) => void;
}

export function MenuBar({
  theme,
  dirty,
  browserOpen,
  aiOpen,
  onToggleBrowser,
  onToggleAi,
  onToggleTheme,
  onOpenPalette,
  onOpenShortcuts,
  onAction,
}: MenuBarProps) {
  const [fileMenuOpen, setFileMenuOpen] = useState(false);

  const runFileAction = (action: string) => {
    setFileMenuOpen(false);
    onAction(action);
  };

  return (
    <header className="glass-panel relative z-30 flex h-9 shrink-0 items-center justify-between border-x-0 border-t-0 px-3 text-xs">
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
        <nav className="flex items-center gap-0.5" aria-label="Meniu principal">
          <div className="relative">
            <button
              className="rounded px-2 py-1 text-[var(--fg-2)] transition-colors hover:bg-[var(--glass-hover)] hover:text-[var(--fg)]"
              onClick={() => setFileMenuOpen((v) => !v)}
            >
              File
            </button>
            {fileMenuOpen && (
              <div
                className="glass-panel absolute top-full left-0 mt-1 flex w-44 flex-col gap-0.5 rounded-md p-1 shadow-lg"
                onMouseLeave={() => setFileMenuOpen(false)}
              >
                <button
                  className="rounded px-2.5 py-1.5 text-left text-[var(--fg)] hover:bg-[var(--acc-soft)]"
                  onClick={() => runFileAction("open-project")}
                >
                  Open Project (.0x)...
                </button>
                <button
                  className="rounded px-2.5 py-1.5 text-left text-[var(--fg)] hover:bg-[var(--acc-soft)]"
                  onClick={() => runFileAction("save-project")}
                >
                  Save Project (.0x)...
                </button>
                <button
                  className="rounded px-2.5 py-1.5 text-left text-[var(--fg)] hover:bg-[var(--acc-soft)]"
                  onClick={() => runFileAction("export-wav")}
                >
                  Export WAV...
                </button>
              </div>
            )}
          </div>
          <button
            className="rounded px-2 py-1 text-[var(--fg-2)] transition-colors hover:bg-[var(--glass-hover)] hover:text-[var(--fg)]"
            onClick={() => onAction("undo")}
          >
            Edit
          </button>
          <button
            className="rounded px-2 py-1 text-[var(--fg-2)] transition-colors hover:bg-[var(--glass-hover)] hover:text-[var(--fg)]"
            onClick={() => onAction("add-track")}
          >
            Track
          </button>
          <button
            className="rounded px-2 py-1 text-[var(--fg-2)] transition-colors hover:bg-[var(--glass-hover)] hover:text-[var(--fg)]"
            onClick={() => onAction("toggle-bottom")}
          >
            View
          </button>
          <button
            className="rounded px-2 py-1 text-[var(--fg-2)] transition-colors hover:bg-[var(--glass-hover)] hover:text-[var(--fg)]"
            onClick={onOpenShortcuts}
          >
            Help
          </button>
        </nav>
      </div>

      <div className="flex items-center gap-2">
        <button
          className="daw-btn"
          data-active={browserOpen}
          aria-expanded={browserOpen}
          aria-controls="browser-sidebar"
          onClick={onToggleBrowser}
          title="Arată / ascunde Browser (Ctrl+B)"
        >
          <PanelLeft size={13} />
          Browser
        </button>
        <button
          className="daw-btn"
          data-active={aiOpen}
          aria-expanded={aiOpen}
          aria-controls="ai-workspace"
          onClick={onToggleAi}
        >
          <Sparkles size={13} />
          AI Engineer
        </button>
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
