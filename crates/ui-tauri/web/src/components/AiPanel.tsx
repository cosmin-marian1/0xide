import { Check, Sparkles, X } from "lucide-react";
import { useState } from "react";
import { clampVocalParams, diffVocalParams } from "../lib/ai";
import {
  runAiMix,
  type AiEngineerResponse,
  type Provider,
  type TrackId,
  type TrackSnapshot,
  type VocalChainParams,
} from "../lib/ipc";

interface AiPanelProps {
  track: TrackSnapshot | undefined;
  isThinking: boolean;
  onThinkingChange: (thinking: boolean) => void;
  onApplyParams: (trackId: TrackId, params: VocalChainParams) => void;
  onNotify: (msg: string) => void;
}

export function AiPanel({
  track,
  isThinking,
  onThinkingChange,
  onApplyParams,
  onNotify,
}: AiPanelProps) {
  const [provider, setProvider] = useState<Provider>("Ollama");
  const [model, setModel] = useState("llama3.1:8b");
  const [prompt, setPrompt] = useState("Vocal curat, prezent, controlat pe dinamica");
  const [proposal, setProposal] = useState<{
    targetTrackId: TrackId;
    response: AiEngineerResponse;
  } | null>(null);
  const [error, setError] = useState<string | null>(null);

  const handleAnalyze = async () => {
    if (!track) return;
    const targetTrackId = track.id;
    setError(null);
    setProposal(null);
    onThinkingChange(true);
    try {
      const res = await runAiMix({
        provider,
        base_url: null,
        api_key: null,
        model,
        user_prompt: prompt,
        current_params: track.params,
        analysis: {
          sample_rate: 48000,
          duration_sec: 10,
          integrated_lufs: -18,
          true_peak_db: -2,
          rms_db: -20,
          crest_factor_db: 14,
          noise_floor_db: -64,
          band_sub_db: -38,
          band_mud_db: -24,
          band_boxy_db: -26,
          band_presence_db: -22,
          band_sibilance_db: -28,
          band_air_db: -32,
        },
      });
      setProposal({
        targetTrackId,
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
    proposal && track
      ? diffVocalParams(track.params, proposal.response.suggested_params)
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
          onChange={(e) => setProvider(e.target.value as Provider)}
          className="daw-input"
          aria-label="Provider AI"
        >
          <option value="Ollama">Ollama</option>
          <option value="OpenAiCompatible">OpenAI API</option>
        </select>
        <input
          type="text"
          value={model}
          onChange={(e) => setModel(e.target.value)}
          className="daw-input"
          placeholder="Model"
          aria-label="Model AI"
        />
      </div>

      <textarea
        rows={3}
        value={prompt}
        onChange={(e) => setPrompt(e.target.value)}
        className="daw-input resize-none"
        placeholder="Descrie sunetul dorit..."
        aria-label="Prompt AI"
      />

      <button
        className="daw-btn py-1.5"
        data-active={isThinking}
        disabled={!track || isThinking}
        onClick={handleAnalyze}
      >
        <Sparkles size={13} />
        {isThinking ? "Analizez..." : "Analyze & Mix"}
      </button>

      {error && (
        <div className="rounded border border-[var(--negative)] p-2 text-[11px] text-[var(--negative)]">
          {error}
        </div>
      )}

      {proposal && (
        <div className="glass-deep flex flex-1 flex-col gap-2 overflow-y-auto rounded p-2">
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
                onNotify(`Parametri AI aplicați pe pista #${proposal.targetTrackId}`);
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
