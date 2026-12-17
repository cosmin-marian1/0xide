import { Check, Eye, EyeOff, Sparkles, X } from "lucide-react";
import { useState } from "react";
import { clampVocalParams, diffVocalParams } from "../lib/ai";
import {
  analyzeTrack,
  linearToDb,
  runAiMix,
  runAiMixFull,
  sendCommand,
  type AiEngineerResponse,
  type AiMixResponse,
  type MixAction,
  type Provider,
  type TrackId,
  type TrackSnapshot,
  type VocalChainParams,
} from "../lib/ipc";

interface AiPanelProps {
  track: TrackSnapshot | undefined;
  tracks: TrackSnapshot[];
  isThinking: boolean;
  onThinkingChange: (thinking: boolean) => void;
  onApplyParams: (trackId: TrackId, params: VocalChainParams) => void;
  onSyncProject: () => Promise<void>;
  onNotify: (msg: string) => void;
}

export function AiPanel({
  track,
  tracks,
  isThinking,
  onThinkingChange,
  onApplyParams,
  onSyncProject,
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
    () => window.localStorage.getItem("0xide-ai-model") ?? "gpt-4o-mini",
  );
  const [prompt, setPrompt] = useState("Clean, present vocal with controlled dynamics");
  const [proposal, setProposal] = useState<{
    targetTrackId: TrackId;
    targetName: string;
    original: VocalChainParams;
    response: AiEngineerResponse;
  } | null>(null);
  const [mixProposal, setMixProposal] = useState<AiMixResponse | null>(null);
  const [checkedActions, setCheckedActions] = useState<Record<number, boolean>>({});
  const [error, setError] = useState<string | null>(null);

  const handleAnalyzeFullMix = async () => {
    if (tracks.length === 0) return;
    setError(null);
    setProposal(null);
    setMixProposal(null);
    onThinkingChange(true);
    try {
      const entries = await Promise.all(
        tracks.map(async (t) => {
          const analysis = await analyzeTrack(t.id);
          return {
            track_id: t.id,
            name: t.name,
            kind: t.kind,
            gain_db: linearToDb(t.gain),
            reverb_send: t.reverb_send,
            delay_send: t.delay_send,
            params: t.params,
            order: t.order,
            device_enabled: t.device_enabled,
            analysis,
          };
        }),
      );
      const mixAnalysis = entries[0]?.analysis;
      if (!mixAnalysis) return;
      const res = await runAiMixFull({
        provider,
        base_url: baseUrl.trim() || null,
        api_key: apiKey.trim() || null,
        model,
        user_prompt: prompt,
        tracks: entries,
        mix_analysis: mixAnalysis,
      });
      setMixProposal(res);
      const initialChecked: Record<number, boolean> = {};
      res.actions.forEach((_, idx) => {
        initialChecked[idx] = true;
      });
      setCheckedActions(initialChecked);
    } catch (e) {
      const msg = e instanceof Error ? e.message : String(e);
      setError(msg);
      onNotify(`AI Mix error: ${msg}`);
    } finally {
      onThinkingChange(false);
    }
  };

  const applySingleMixAction = async (action: MixAction) => {
    switch (action.op) {
      case "SetChainParams":
        await sendCommand({
          SetTrackParams: [action.track, clampVocalParams(action.value)],
        });
        break;
      case "SetGainDb":
        await sendCommand({ SetTrackGainDb: [action.track, action.value] });
        break;
      case "SetSend":
        await sendCommand({
          SetTrackSend: [action.track, action.value.bus, action.value.amount],
        });
        break;
      case "SetOrder":
        await sendCommand({ SetTrackOrder: [action.track, action.value] });
        break;
      case "SetDeviceEnabled":
        await sendCommand({ SetTrackDeviceEnabled: [action.track, action.value] });
        break;
    }
  };

  const applyCheckedMixActions = async () => {
    if (!mixProposal) return;
    const selected = mixProposal.actions.filter((_, idx) => checkedActions[idx]);
    if (selected.length === 0) {
      setMixProposal(null);
      return;
    }
    try {
      await sendCommand("BeginUndoGroup");
      for (const action of selected) {
        await applySingleMixAction(action);
      }
      await sendCommand("EndUndoGroup");
      await onSyncProject();
      onNotify(`Applied ${selected.length} AI mix action(s) (1 undo step)`);
      setMixProposal(null);
    } catch (e) {
      await sendCommand("EndUndoGroup").catch(() => {});
      const msg = e instanceof Error ? e.message : String(e);
      setError(msg);
      onNotify(`AI apply error: ${msg}`);
    }
  };

  const describeAction = (a: MixAction): string => {
    switch (a.op) {
      case "SetChainParams":
        return "Update FX Chain Params";
      case "SetGainDb":
        return `Gain → ${a.value.toFixed(1)} dB`;
      case "SetSend":
        return `${a.value.bus} Send → ${Math.round(a.value.amount * 100)}%`;
      case "SetOrder":
        return `FX Order → [${a.value.join(",")}]`;
      case "SetDeviceEnabled":
        return "Toggle FX Devices";
    }
  };

  const handleAnalyze = async () => {
    if (!track) return;
    const targetTrackId = track.id;
    setError(null);
    setProposal(null);
    onThinkingChange(true);
    try {
      const analysis = await analyzeTrack(targetTrackId);
      const res = await runAiMix({
        provider,
        base_url: baseUrl.trim() || null,
        api_key: apiKey.trim() || null,
        model,
        user_prompt: prompt,
        current_params: track.params,
        analysis,
      });
      setProposal({
        targetTrackId,
        targetName: track.name,
        original: track.params,
        response: {
          ...res,
          suggested_params: clampVocalParams(res.suggested_params),
        },
      });
    } catch (e) {
      const msg = e instanceof Error ? e.message : String(e);
      setError(msg);
      onNotify(`AI error: ${msg}`);
    } finally {
      onThinkingChange(false);
    }
  };

  const diffRows =
    proposal
      ? diffVocalParams(proposal.original, proposal.response.suggested_params)
      : [];

  return (
    <aside className="glass-panel flex w-72 shrink-0 flex-col gap-2.5 border-y-0 border-r-0 p-2.5 text-xs">
      <div className="flex items-center justify-between">
        <span className="flex items-center gap-1.5 font-semibold text-[var(--fg)]">
          <Sparkles size={13} className="text-[var(--acc)]" />
          AI Engineer
        </span>
        {track && (
          <span className="font-mono-num text-[11px] text-[var(--fg-2)]">
            {track.name} (#{track.id})
          </span>
        )}
      </div>

      <div className="grid grid-cols-2 gap-1.5">
        <select
          value={provider}
          onChange={(e) => {
            const next = e.target.value as Provider;
            setProvider(next);
            window.localStorage.setItem("0xide-ai-provider", next);
            if (next === "OpenAiCompatible" && model === "llama3.1:8b") {
              setModel("gpt-4o-mini");
              window.localStorage.setItem("0xide-ai-model", "gpt-4o-mini");
            } else if (next === "Ollama" && model === "gpt-4o-mini") {
              setModel("llama3.1:8b");
              window.localStorage.setItem("0xide-ai-model", "llama3.1:8b");
            }
          }}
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
          placeholder="Model (e.g. gpt-4o-mini)"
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
            placeholder="API Key (sk-..., stored locally)"
            aria-label="API Key"
          />
          <button
            type="button"
            className="rounded p-0.5 text-[var(--fg-muted)] hover:text-[var(--fg)]"
            onClick={() => setShowKey((v) => !v)}
            title={showKey ? "Hide API key" : "Show API key"}
            aria-label={showKey ? "Hide API key" : "Show API key"}
          >
            {showKey ? <EyeOff size={12} /> : <Eye size={12} />}
          </button>
        </div>
      )}

      <textarea
        rows={3}
        value={prompt}
        onChange={(e) => setPrompt(e.target.value)}
        className="daw-input resize-none"
        placeholder="Describe the desired sound..."
        aria-label="Prompt AI"
      />

      <div className="flex gap-1.5">
        <button
          className="daw-btn flex-1 py-1.5"
          data-active={isThinking}
          disabled={!track || isThinking}
          onClick={handleAnalyze}
        >
          <Sparkles size={13} />
          {isThinking ? "Analyzing..." : "Mix Track"}
        </button>
        <button
          className="daw-btn flex-1 py-1.5"
          data-active={isThinking}
          disabled={tracks.length === 0 || isThinking}
          onClick={() => void handleAnalyzeFullMix()}
          title="Analyze & mix all tracks (single undo step on Accept)"
        >
          Mix All
        </button>
      </div>

      {mixProposal && (
        <div className="glass-deep flex flex-1 flex-col gap-2 overflow-y-auto rounded p-2">
          <p className="m-0 text-[11px] leading-relaxed text-[var(--fg-2)]">
            {mixProposal.summary}
          </p>
          <div className="flex flex-col gap-1.5">
            {mixProposal.actions.map((action, idx) => {
              const tName =
                tracks.find((t) => t.id === action.track)?.name ?? `Track #${action.track}`;
              return (
                <label
                  key={idx}
                  className="flex cursor-pointer items-start gap-2 rounded border border-[var(--edge)] p-1.5 text-[11px]"
                >
                  <input
                    type="checkbox"
                    checked={Boolean(checkedActions[idx])}
                    onChange={(e) =>
                      setCheckedActions((prev) => ({
                        ...prev,
                        [idx]: e.target.checked,
                      }))
                    }
                    className="mt-0.5"
                  />
                  <div className="min-w-0 flex-1">
                    <div className="font-medium text-[var(--fg)]">
                      {tName}: <span className="text-[var(--acc)]">{describeAction(action)}</span>
                    </div>
                    <div className="text-[10px] text-[var(--fg-muted)]">{action.reason}</div>
                  </div>
                </label>
              );
            })}
          </div>
          {mixProposal.rejected.length > 0 && (
            <div className="text-[10px] text-[var(--warn)]">
              Rejected: {mixProposal.rejected.join("; ")}
            </div>
          )}
          <div className="mt-auto flex gap-1.5 pt-1">
            <button
              className="daw-btn flex-1"
              data-active="true"
              onClick={() => void applyCheckedMixActions()}
            >
              <Check size={12} />
              Accept
            </button>
            <button
              className="daw-btn flex-1"
              onClick={() => setMixProposal(null)}
            >
              <X size={12} />
              Reject
            </button>
          </div>
        </div>
      )}

      {error && (
        <div className="rounded border border-[var(--negative)] p-2 text-[11px] text-[var(--negative)]">
          {error}
        </div>
      )}

      {proposal && (
        <div className="glass-deep flex flex-1 flex-col gap-2 overflow-y-auto rounded p-2">
          <p className="m-0 font-medium text-[var(--fg)]">Suggestion for {proposal.targetName}</p>
          <p className="m-0 text-[11px] leading-relaxed text-[var(--fg-2)]">
            {proposal.response.explanation}
          </p>
          <div className="flex flex-col gap-1">
            {diffRows.map((row) => (
              <div
                key={row.label}
                className="font-mono-num flex items-center justify-between text-[11px]"
              >
                <span className="text-[var(--fg-2)]">{row.label}</span>
                <span>
                  <span className="text-[var(--fg-muted)]">{row.before}</span> →{" "}
                  <span className="text-[var(--acc)]">{row.after}</span>
                </span>
              </div>
            ))}
          </div>
          <div className="mt-auto flex gap-1.5 pt-1">
            <button
              className="daw-btn flex-1"
              data-active="true"
              onClick={() => {
                onApplyParams(
                  proposal.targetTrackId,
                  clampVocalParams(proposal.response.suggested_params),
                );
                onNotify(`AI parameters applied to track #${proposal.targetTrackId}`);
                setProposal(null);
              }}
            >
              <Check size={12} />
              Accept
            </button>
            <button
              className="daw-btn flex-1"
              onClick={() => setProposal(null)}
            >
              <X size={12} />
              Reject
            </button>
          </div>
        </div>
      )}
    </aside>
  );
}
