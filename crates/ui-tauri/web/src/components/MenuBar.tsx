import { Command, Palette, PanelLeft, Sparkles } from "lucide-react";
import { useState } from "react";

export type AppTheme = "lilac" | "amber" | "crimson" | "emerald" | "ocean" | "light";

const THEMES: Array<{ id: AppTheme; label: string; swatch: string }> = [
  { id: "lilac", label: "Mov (Default)", swatch: "#c9a7ff" },
  { id: "amber", label: "Portocaliu", swatch: "#fb923c" },
  { id: "crimson", label: "Roșu închis", swatch: "#f43f5e" },
  { id: "emerald", label: "Smarald", swatch: "#34d399" },
  { id: "ocean", label: "Ocean", swatch: "#60a5fa" },
  { id: "light", label: "Light", swatch: "#f4f1f9" },
];

interface MenuBarProps {
  theme: AppTheme;
  dirty: boolean;
  browserOpen: boolean;
  aiOpen: boolean;
  onToggleBrowser: () => void;
  onToggleAi: () => void;
  onSelectTheme: (theme: AppTheme) => void;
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
  onSelectTheme,
  onOpenPalette,
  onOpenShortcuts,
  onAction,
}: MenuBarProps) {
  const [fileMenuOpen, setFileMenuOpen] = useState(false);
  const [themeMenuOpen, setThemeMenuOpen] = useState(false);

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
        <div className="relative">
          <button
            className="daw-btn"
            data-active={themeMenuOpen}
            onClick={() => setThemeMenuOpen((v) => !v)}
            title="Alege tema de fundal"
            aria-label="Alege tema"
          >
            <Palette size={13} />
            <span>Theme</span>
          </button>
          {themeMenuOpen && (
            <div
              className="glass-panel absolute top-full right-0 mt-1 flex w-44 flex-col gap-0.5 rounded-md p-1 shadow-lg"
              onMouseLeave={() => setThemeMenuOpen(false)}
            >
              {THEMES.map((item) => (
                <button
                  key={item.id}
                  className={`flex items-center gap-2 rounded px-2.5 py-1.5 text-left text-[var(--fg)] hover:bg-[var(--acc-soft)] ${
                    theme === item.id ? "bg-[var(--acc-soft)] font-semibold" : ""
                  }`}
                  onClick={() => {
                    onSelectTheme(item.id);
                    setThemeMenuOpen(false);
                  }}
                >
                  <span
                    className="inline-block h-2.5 w-2.5 shrink-0 rounded-full border border-white/30"
                    style={{ backgroundColor: item.swatch }}
                  />
                  <span>{item.label}</span>
                </button>
              ))}
            </div>
          )}
        </div>
      </div>
    </header>
  );
}
