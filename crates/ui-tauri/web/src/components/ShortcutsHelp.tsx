import { X } from "lucide-react";

interface ShortcutsHelpProps {
  open: boolean;
  onClose: () => void;
}

const SHORTCUTS = [
  ["Space", "Play / Stop (loops active selection)"],
  ["R", "Start / Stop Record"],
  ["M", "Mute selected track"],
  ["S", "Solo selected track"],
  ["B", "Toggle FX bypass on selected track"],
  ["Shift+Drag", "Select time range on track (or Select mode)"],
  ["Del", "Delete selection or clip on selected track"],
  ["Ctrl+Z", "Undo"],
  ["Ctrl+Shift+Z", "Redo"],
  ["Ctrl+K", "Command Palette"],
  ["Ctrl+B", "Toggle Browser sidebar"],
  ["?", "Show / hide shortcuts"],
  ["Esc", "Stop / Close dialog"],
];

export function ShortcutsHelp({ open, onClose }: ShortcutsHelpProps) {
  if (!open) return null;
  return (
    <div
      className="fixed inset-0 z-50 flex items-center justify-center bg-black/50 p-4"
      onClick={onClose}
    >
      <div
        className="glass-panel flex w-full max-w-md flex-col gap-3 rounded-md p-4 text-xs"
        onClick={(e) => e.stopPropagation()}
        role="dialog"
        aria-label="Keyboard Shortcuts"
      >
        <div className="flex items-center justify-between">
          <h2 className="m-0 text-sm font-semibold text-[var(--fg)]">Keyboard Shortcuts</h2>
          <button className="daw-btn px-1.5" onClick={onClose} aria-label="Close">
            <X size={13} />
          </button>
        </div>
        <div className="flex flex-col gap-1.5">
          {SHORTCUTS.map(([key, desc]) => (
            <div
              key={key}
              className="flex items-center justify-between border-b border-[var(--edge)] pb-1"
            >
              <span className="text-[var(--fg-2)]">{desc}</span>
              <kbd className="font-mono-num rounded border border-[var(--edge)] bg-[var(--glass-deep)] px-1.5 py-0.5 text-[11px] text-[var(--acc)]">
                {key}
              </kbd>
            </div>
          ))}
        </div>
      </div>
    </div>
  );
}
