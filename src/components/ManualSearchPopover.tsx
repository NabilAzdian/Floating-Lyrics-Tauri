import { FormEvent, useEffect, useState } from 'react';
import type { LrcLibRecord } from '../types/smtc';

interface ManualSearchPopoverProps {
  initialQuery: string;
  onSelect: (record: LrcLibRecord) => void;
  onClose: () => void;
}

function formatDuration(seconds: number): string {
  if (!seconds || seconds <= 0) return '--:--';
  const total = Math.round(seconds);
  const mins = Math.floor(total / 60);
  const secs = total % 60;
  return `${mins}:${String(secs).padStart(2, '0')}`;
}

export function ManualSearchPopover({
  initialQuery,
  onSelect,
  onClose,
}: ManualSearchPopoverProps) {
  const [query, setQuery] = useState(initialQuery);
  const [results, setResults] = useState<LrcLibRecord[]>([]);
  const [loading, setLoading] = useState(false);
  const [error, setError] = useState<string | null>(null);
  const [searchedOnce, setSearchedOnce] = useState(false);

  const runSearch = async (q: string) => {
    const trimmed = q.trim();
    if (!trimmed) return;

    setLoading(true);
    setError(null);
    setSearchedOnce(true);

    try {
      const items = await window.smtcApi.searchLyrics(trimmed);
      setResults(items);
    } catch (err) {
      setError(err instanceof Error ? err.message : 'Gagal mencari lirik');
      setResults([]);
    } finally {
      setLoading(false);
    }
  };

  useEffect(() => {
    setQuery(initialQuery);
    if (initialQuery.trim()) {
      void runSearch(initialQuery);
    }
  }, [initialQuery]);

  const handleSubmit = (e: FormEvent) => {
    e.preventDefault();
    void runSearch(query);
  };

  return (
    <div
      data-interactive="true"
      data-no-drag="true"
      className="absolute inset-x-2 top-2 bottom-2 z-30 flex flex-col rounded-xl border border-white/20 bg-zinc-950/94 p-3 shadow-2xl backdrop-blur-2xl"
    >
      <div className="mb-2 flex items-center justify-between gap-2">
        <span className="text-xs font-semibold text-zinc-100">Cari Lirik Manual (LRCLIB)</span>
        <button
          type="button"
          onClick={onClose}
          className="rounded-md px-1.5 py-0.5 text-xs text-zinc-400 transition hover:bg-white/10 hover:text-white"
        >
          Tutup
        </button>
      </div>

      <form onSubmit={handleSubmit} className="mb-2 flex gap-1.5">
        <input
          type="text"
          value={query}
          onChange={(e) => setQuery(e.target.value)}
          placeholder="Judul lagu atau artis..."
          autoFocus
          className="min-w-0 flex-1 rounded-lg border border-white/15 bg-white/8 px-2.5 py-1 text-xs text-white placeholder-zinc-500 outline-none focus:border-white/40"
        />
        <button
          type="submit"
          disabled={loading || !query.trim()}
          className="shrink-0 rounded-lg bg-white px-3 py-1 text-xs font-semibold text-zinc-950 transition hover:bg-zinc-200 disabled:opacity-40"
        >
          {loading ? '...' : 'Cari'}
        </button>
      </form>

      <div className="lyrics-scroll min-h-0 flex-1 overflow-y-auto pr-1">
        {error ? (
          <div className="py-6 text-center text-xs text-rose-300">{error}</div>
        ) : loading ? (
          <div className="py-6 text-center text-xs text-zinc-400">Mencari di LRCLIB...</div>
        ) : results.length === 0 ? (
          <div className="py-6 text-center text-xs text-zinc-400">
            {searchedOnce ? 'Tidak ada hasil yang cocok' : 'Ketik judul atau artis lalu tekan Cari'}
          </div>
        ) : (
          <div className="flex flex-col gap-1">
            {results.map((item) => {
              const badge = item.syncedLyrics?.trim()
                ? { label: 'Synced', cls: 'bg-emerald-500/20 text-emerald-300' }
                : item.instrumental
                  ? { label: 'Instr.', cls: 'bg-sky-500/20 text-sky-300' }
                  : { label: 'Plain', cls: 'bg-amber-500/20 text-amber-200' };

              return (
                <button
                  key={item.id}
                  type="button"
                  onClick={() => onSelect(item)}
                  className="flex w-full items-center justify-between gap-2 rounded-lg border border-white/5 bg-white/5 px-2.5 py-1.5 text-left transition hover:border-white/20 hover:bg-white/12"
                >
                  <div className="min-w-0 flex-1">
                    <div className="truncate text-xs font-medium text-white">
                      {item.trackName}
                    </div>
                    <div className="truncate text-[11px] text-zinc-400">
                      {item.artistName}
                      {item.albumName ? ` • ${item.albumName}` : ''}
                    </div>
                  </div>
                  <div className="flex shrink-0 items-center gap-1.5">
                    <span className="font-mono text-[10px] text-zinc-400">
                      {formatDuration(item.duration)}
                    </span>
                    <span className={`rounded px-1.5 py-0.5 text-[10px] font-medium ${badge.cls}`}>
                      {badge.label}
                    </span>
                  </div>
                </button>
              );
            })}
          </div>
        )}
      </div>
    </div>
  );
}
