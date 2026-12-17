import {
  Check,
  Eye,
  EyeOff,
  Loader2,
  Send,
  Settings,
  Sparkles,
  Trash2,
  X,
} from "lucide-react";
import { useEffect, useRef, useState } from "react";
import { chatActionLabel, chatActionsToCommands } from "../lib/aiChat";
import {
  analyzeTrack,
  fetchProjectSnapshot,
  linearToDb,
  runAiChat,
  type AiChatMessage,
  type AudioAnalysisReport,
  type ChatAction,
  type ChatRole,
  type EngineCommand,
  type ProjectContext,
  type ProjectSnapshot,
  type Provider,
  type TrackId,
} from "../lib/ipc";

const CHAT_STORAGE_KEY = "0xide-ai-chat-v1";
const DEFAULT_OPENAI_MODEL = "gpt-4.1-mini";
const DEFAULT_OLLAMA_MODEL = "llama3.1:8b";

interface UiChatMessage {
  id: string;
  role: ChatRole;
  content: string;
  actions?: ChatAction[];
  rejected?: string[];
  ts: number;
}

interface AiPanelProps {
  project: ProjectSnapshot;
  isThinking: boolean;
  onThinkingChange: (thinking: boolean) => void;
  onRunCommands: (commands: EngineCommand[]) => Promise<void>;
  onNotify: (msg: string) => void;
}

function loadMessages(): UiChatMessage[] {
  try {
    const raw = window.localStorage.getItem(CHAT_STORAGE_KEY);
    if (!raw) return [];
    const parsed: unknown = JSON.parse(raw);
    if (!Array.isArray(parsed)) return [];
    return parsed
      .filter((item): item is UiChatMessage => {
        if (!item || typeof item !== "object") return false;
        const msg = item as Partial<UiChatMessage>;
        return (
          typeof msg.id === "string" &&
          (msg.role === "user" || msg.role === "assistant") &&
          typeof msg.content === "string"
        );
      })
      .slice(-100);
  } catch {
    return [];
  }
}

function historyContent(message: UiChatMessage): string {
  if (message.role !== "assistant") return message.content;
  // Do not feed bracketed "Applied actions" summaries back to the model: it
  // imitates that pattern in replies instead of returning executable actions.
  return message.content
    .replace(/\n*\[Applied actions:[^\]]*\]/gi, "")
    .trim();
}

export function AiPanel({
  project,
  isThinking,
  onThinkingChange,
  onRunCommands,
  onNotify,
}: AiPanelProps) {
  const [provider, setProvider] = useState<Provider>(() => {
    const saved = window.localStorage.getItem("0xide-ai-provider");
    return saved === "OpenAiCompatible" ? "OpenAiCompatible" : "Ollama";
  });
  const [baseUrl, setBaseUrl] = useState(
    () => window.localStorage.getItem("0xide-ai-base-url") ?? "",
  );
  const [apiKey, setApiKey] = useState(
    () => window.localStorage.getItem("0xide-ai-api-key") ?? "",
  );
  const [showKey, setShowKey] = useState(false);
  const [model, setModel] = useState(
    () => window.localStorage.getItem("0xide-ai-model") ?? DEFAULT_OPENAI_MODEL,
  );
  const [showConfig, setShowConfig] = useState(false);
  const [messages, setMessages] = useState<UiChatMessage[]>(loadMessages);
  const [prompt, setPrompt] = useState("");
  const [error, setError] = useState<string | null>(null);
  const nonceRef = useRef(1);
  const scrollRef = useRef<HTMLDivElement | null>(null);
  const analysisCacheRef = useRef<Map<string, AudioAnalysisReport>>(new Map());

  useEffect(() => {
    try {
      if (messages.length === 0) {
        window.localStorage.removeItem(CHAT_STORAGE_KEY);
      } else {
        window.localStorage.setItem(
          CHAT_STORAGE_KEY,
          JSON.stringify(messages.slice(-100)),
        );
      }
    } catch {
      // localStorage may be unavailable/full; chat still works for this session.
    }
  }, [messages]);

  useEffect(() => {
    const node = scrollRef.current;
    if (node) node.scrollTop = node.scrollHeight;
  }, [messages, isThinking, error]);

  const nextMessageId = (role: ChatRole) => {
    const id = `${Date.now()}-${nonceRef.current}-${role}`;
    nonceRef.current += 1;
    return id;
  };

  const collectAnalyses = async (currentProject: ProjectSnapshot) => {
    const reports = new Map<TrackId, AudioAnalysisReport>();
    await Promise.all(
      currentProject.tracks
        .filter((track) => track.clips.length > 0)
        .map(async (track) => {
          const signature = `${track.id}:${track.clips
            .map((clip) => `${clip.id}:${clip.start_sec}:${clip.dur_sec}:${clip.name}`)
            .join("|")}`;
          let report = analysisCacheRef.current.get(signature);
          if (!report) {
            try {
              report = await analyzeTrack(track.id);
              analysisCacheRef.current.set(signature, report);
            } catch {
              return;
            }
          }
          reports.set(track.id, report);
        }),
    );
    return reports;
  };

  const sendMessage = async () => {
    const text = prompt.trim();
    if (!text || isThinking) return;
    setError(null);
    const userMessage: UiChatMessage = {
      id: nextMessageId("user"),
      role: "user",
      content: text,
      ts: Date.now(),
    };
    const history: AiChatMessage[] = [...messages, userMessage]
      .slice(-24)
      .map((message) => ({
        role: message.role,
        content: historyContent(message),
      }));
    setMessages((previous) => [...previous, userMessage]);
    setPrompt("");
    onThinkingChange(true);
    try {
      const fresh = await fetchProjectSnapshot();
      const currentProject = fresh ?? project;
      const analyses = await collectAnalyses(currentProject);
      const context: ProjectContext = {
        bpm: currentProject.bpm,
        tracks: currentProject.tracks.map((track) => ({
          id: track.id,
          name: track.name,
          kind: track.kind,
          enabled: track.enabled,
          mute: track.mute,
          solo: track.solo,
          gain_db: linearToDb(track.gain),
          reverb_send: track.reverb_send,
          delay_send: track.delay_send,
          params: track.params,
          order: track.order,
          device_enabled: track.device_enabled,
          plugins: track.plugins ?? [],
          clips: track.clips.map((clip) => ({
            id: clip.id,
            name: clip.name,
            start_sec: clip.start_sec,
            dur_sec: clip.dur_sec,
          })),
          analysis: analyses.get(track.id) ?? null,
        })),
      };
      const response = await runAiChat({
        provider,
        base_url: baseUrl.trim() || null,
        api_key: apiKey.trim() || null,
        model: model.trim() || DEFAULT_OPENAI_MODEL,
        messages: history,
        project: context,
      });
      const conversion = chatActionsToCommands(response.actions, currentProject.tracks);
      let actionError: string | null = null;
      if (conversion.commands.length > 0) {
        try {
          await onRunCommands(conversion.commands);
        } catch (e) {
          actionError = e instanceof Error ? e.message : String(e);
        }
      }
      const rejected = [...response.rejected, ...conversion.rejected];
      let reply =
        response.reply.trim() ||
        (response.actions.length > 0 ? "Updated the project." : "Done.");
      if (conversion.commands.length === 0) reply += "\n\nNo project changes applied.";
      if (actionError) reply += `\n\n⚠️ Could not apply changes: ${actionError}`;
      const assistantMessage: UiChatMessage = {
        id: nextMessageId("assistant"),
        role: "assistant",
        content: reply,
        actions: response.actions,
        rejected,
        ts: Date.now(),
      };
      setMessages((previous) => [...previous, assistantMessage]);
      if (conversion.commands.length > 0 && !actionError) {
        onNotify(`AI applied ${conversion.commands.length} change(s) (1 undo step)`);
      } else if (rejected.length > 0) {
        onNotify(`AI reply (${rejected.length} action(s) rejected)`);
      }
    } catch (e) {
      const message = e instanceof Error ? e.message : String(e);
      setError(message);
      onNotify(`AI chat error: ${message}`);
    } finally {
      onThinkingChange(false);
    }
  };

  const clearChat = () => {
    if (messages.length === 0) return;
    if (!window.confirm("Clear this chat? Changes already applied stay in the project.")) return;
    setMessages([]);
    setError(null);
  };

  const changeProvider = (next: Provider) => {
    setProvider(next);
    window.localStorage.setItem("0xide-ai-provider", next);
    if (
      next === "OpenAiCompatible" &&
      (model === DEFAULT_OLLAMA_MODEL || model.trim() === "" || model.startsWith("llama"))
    ) {
      setModel(DEFAULT_OPENAI_MODEL);
      window.localStorage.setItem("0xide-ai-model", DEFAULT_OPENAI_MODEL);
    } else if (
      next === "Ollama" &&
      (model === DEFAULT_OPENAI_MODEL || model === "gpt-4o-mini" || model.startsWith("gpt-"))
    ) {
      setModel(DEFAULT_OLLAMA_MODEL);
      window.localStorage.setItem("0xide-ai-model", DEFAULT_OLLAMA_MODEL);
    }
  };

  return (
    <aside className="glass-panel flex w-80 shrink-0 flex-col gap-2 border-y-0 border-r-0 p-2.5 text-xs">
      <div className="flex items-center justify-between gap-1">
        <span className="flex items-center gap-1.5 font-semibold text-[var(--fg)]">
          <Sparkles size={13} className="text-[var(--acc)]" />
          AI Chat
        </span>
        <div className="flex items-center gap-1">
          <span className="font-mono-num hidden max-w-28 truncate text-[10px] text-[var(--fg-muted)] xl:inline">
            {model || DEFAULT_OPENAI_MODEL}
          </span>
          <button
            type="button"
            className="rounded p-1 text-[var(--fg-2)] transition-colors hover:bg-[var(--glass-hover)] hover:text-[var(--fg)]"
            data-active={showConfig}
            onClick={() => setShowConfig((open) => !open)}
            title="AI Chat settings"
            aria-label="AI Chat settings"
            aria-expanded={showConfig}
          >
            <Settings size={13} />
          </button>
          <button
            type="button"
            className="rounded p-1 text-[var(--fg-2)] transition-colors hover:bg-[var(--glass-hover)] hover:text-[var(--fg)]"
            onClick={clearChat}
            title="Clear chat"
            aria-label="Clear chat"
            disabled={messages.length === 0}
          >
            <Trash2 size={13} />
          </button>
        </div>
      </div>

      {showConfig && (
        <div className="glass-deep flex flex-col gap-1.5 rounded p-2">
          <div className="grid grid-cols-2 gap-1.5">
            <select
              value={provider}
              onChange={(e) => changeProvider(e.target.value as Provider)}
              className="daw-input"
              aria-label="AI Provider"
            >
              <option value="OpenAiCompatible">OpenAI / Compatible</option>
              <option value="Ollama">Ollama (Local)</option>
            </select>
            <input
              type="text"
              value={model}
              onChange={(e) => {
                setModel(e.target.value);
                window.localStorage.setItem("0xide-ai-model", e.target.value);
              }}
              className="daw-input"
              placeholder={`Model (e.g. ${DEFAULT_OPENAI_MODEL})`}
              aria-label="AI Model"
            />
          </div>
          <input
            type="text"
            value={baseUrl}
            onChange={(e) => {
              setBaseUrl(e.target.value);
              window.localStorage.setItem("0xide-ai-base-url", e.target.value);
            }}
            className="daw-input"
            placeholder={
              provider === "OpenAiCompatible"
                ? "Base URL (default: https://api.openai.com/v1)"
                : "Base URL (default: http://localhost:11434/v1)"
            }
            aria-label="API Base URL"
          />
          {provider === "OpenAiCompatible" && (
            <div className="daw-input flex items-center gap-1 py-1">
              <input
                type={showKey ? "text" : "password"}
                value={apiKey}
                onChange={(e) => {
                  setApiKey(e.target.value);
                  window.localStorage.setItem("0xide-ai-api-key", e.target.value);
                }}
                className="min-w-0 flex-1 bg-transparent text-xs text-[var(--fg)] outline-none placeholder:text-[var(--fg-muted)]"
                placeholder="API Key (stored locally)"
                aria-label="API Key"
              />
              <button
                type="button"
                className="rounded p-0.5 text-[var(--fg-muted)] hover:text-[var(--fg)]"
                onClick={() => setShowKey((value) => !value)}
                title={showKey ? "Hide API key" : "Show API key"}
                aria-label={showKey ? "Hide API key" : "Show API key"}
              >
                {showKey ? <EyeOff size={12} /> : <Eye size={12} />}
              </button>
            </div>
          )}
          <p className="m-0 text-[10px] leading-snug text-[var(--fg-muted)]">
            {provider === "OpenAiCompatible"
              ? "OpenAI or any OpenAI-compatible /v1/chat/completions endpoint."
              : "Local Ollama server; no API key required."}
          </p>
        </div>
      )}

      <div
        ref={scrollRef}
        className="flex min-h-0 flex-1 flex-col gap-2 overflow-y-auto pr-0.5"
        aria-label="AI chat messages"
        aria-live="polite"
      >
        {messages.length === 0 && (
          <div className="glass-deep rounded p-2.5 text-[11px] leading-relaxed text-[var(--fg-2)]">
            <p className="m-0 font-medium text-[var(--fg)]">Chat with your project</p>
            <p className="m-0 mt-1">
              Ask me to mix, check levels or change any value: tempo, tracks, gain,
              sends, chain/EQ, devices and clips. Applied changes are grouped into one
              undo step, and this chat is remembered locally.
            </p>
            <p className="m-0 mt-1 text-[var(--fg-muted)]">
              Use the gear for provider / model / API key.
            </p>
          </div>
        )}
        {messages.map((message) => {
          const isUser = message.role === "user";
          return (
            <div
              key={message.id}
              className={`flex flex-col gap-1 rounded p-2 text-[11px] leading-relaxed ${
                isUser
                  ? "ml-3 self-end border border-[var(--acc-edge)] bg-[var(--acc-soft)] text-[var(--fg)]"
                  : "mr-2 self-start border border-[var(--edge)] bg-[var(--glass-deep)] text-[var(--fg-2)]"
              }`}
            >
              <div className="whitespace-pre-wrap break-words">{message.content}</div>
              {message.actions && message.actions.length > 0 && (
                <ul className="m-0 flex list-none flex-col gap-0.5 border-t border-[var(--edge)] p-0 pt-1">
                  {message.actions.map((action, index) => (
                    <li
                      key={`${message.id}-${index}`}
                      className="flex items-start gap-1 text-[10px] text-[var(--fg-2)]"
                    >
                      <Check size={10} className="mt-0.5 shrink-0 text-[var(--acc)]" />
                      <span className="break-words">{chatActionLabel(action)}</span>
                    </li>
                  ))}
                </ul>
              )}
              {message.rejected && message.rejected.length > 0 && (
                <div className="flex items-start gap-1 text-[10px] text-[var(--warn)]">
                  <X size={10} className="mt-0.5 shrink-0" />
                  <span className="break-words">{message.rejected.join("; ")}</span>
                </div>
              )}
            </div>
          );
        })}
        {isThinking && (
          <div className="mr-2 flex items-center gap-1.5 self-start rounded border border-[var(--edge)] bg-[var(--glass-deep)] p-2 text-[11px] text-[var(--fg-2)]">
            <Loader2 size={12} className="animate-spin text-[var(--acc)]" />
            Thinking...
          </div>
        )}
      </div>

      {error && (
        <div className="rounded border border-[var(--negative)] p-2 text-[11px] leading-snug text-[var(--negative)]">
          {error}
        </div>
      )}

      <div className="glass-deep flex items-end gap-1.5 rounded p-1.5">
        <textarea
          rows={2}
          value={prompt}
          onChange={(e) => setPrompt(e.target.value)}
          onKeyDown={(e) => {
            if (e.key === "Enter" && !e.shiftKey) {
              e.preventDefault();
              void sendMessage();
            }
          }}
          className="min-h-9 min-w-0 flex-1 resize-none bg-transparent px-1 py-0.5 text-xs text-[var(--fg)] outline-none placeholder:text-[var(--fg-muted)]"
          placeholder="Ask the AI or describe a change..."
          aria-label="Chat with AI"
          disabled={isThinking}
        />
        <button
          type="button"
          className="daw-btn shrink-0 py-1.5"
          data-active="true"
          disabled={isThinking || !prompt.trim()}
          onClick={() => void sendMessage()}
          title="Send (Enter); Shift+Enter for a new line"
          aria-label="Send chat message"
        >
          <Send size={12} />
        </button>
      </div>
    </aside>
  );
}
