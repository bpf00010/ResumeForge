import { useEffect, useMemo, useRef, useState } from "react";
import type { ModelInfo } from "../api/types";

interface ModelComboboxProps {
  value: string;
  onChange: (value: string) => void;
  models: ModelInfo[];
  placeholder?: string;
}

export function ModelCombobox({
  value,
  onChange,
  models,
  placeholder = "Select or type model ID...",
}: ModelComboboxProps) {
  const [open, setOpen] = useState(false);
  const [filter, setFilter] = useState("");
  const [activeIndex, setActiveIndex] = useState(0);
  const containerRef = useRef<HTMLDivElement | null>(null);

  const filtered = useMemo(() => {
    const q = filter.trim().toLowerCase();
    if (!q) return models;
    return models.filter(
      (m) => m.id.toLowerCase().includes(q) || m.name.toLowerCase().includes(q),
    );
  }, [models, filter]);

  useEffect(() => {
    setActiveIndex(0);
  }, [filter, models]);

  useEffect(() => {
    const onDocMouseDown = (e: MouseEvent) => {
      if (containerRef.current && !containerRef.current.contains(e.target as Node)) {
        setOpen(false);
        setFilter("");
      }
    };
    document.addEventListener("mousedown", onDocMouseDown);
    return () => document.removeEventListener("mousedown", onDocMouseDown);
  }, []);

  const selectModel = (id: string) => {
    onChange(id);
    setFilter("");
    setOpen(false);
  };

  const handleKeyDown = (e: React.KeyboardEvent<HTMLInputElement>) => {
    if (!open && (e.key === "ArrowDown" || e.key === "ArrowUp")) {
      setOpen(true);
      e.preventDefault();
      return;
    }
    if (!open) return;

    if (e.key === "ArrowDown") {
      e.preventDefault();
      setActiveIndex((i) => Math.min(filtered.length - 1, i + 1));
    } else if (e.key === "ArrowUp") {
      e.preventDefault();
      setActiveIndex((i) => Math.max(0, i - 1));
    } else if (e.key === "Enter" && filtered.length > 0) {
      e.preventDefault();
      const picked = filtered[activeIndex] ?? filtered[0];
      if (picked) selectModel(picked.id);
    } else if (e.key === "Escape") {
      setOpen(false);
      setFilter("");
    }
  };

  return (
    <div className="combobox" ref={containerRef}>
      <div className="combobox-input-wrap">
        <input
          type="text"
          className="mono"
          value={open ? filter : value}
          placeholder={open && value ? `Current: ${value} (type to filter)` : placeholder}
          onFocus={() => {
            setOpen(true);
            setFilter("");
          }}
          onChange={(e) => {
            const v = e.target.value;
            setFilter(v);
            onChange(v);
            if (!open) setOpen(true);
          }}
          onKeyDown={handleKeyDown}
        />
        <button
          type="button"
          className="combobox-toggle"
          title="Toggle models list"
          onClick={() => {
            setOpen((v) => !v);
            setFilter("");
          }}
        >
          {open ? "▲" : "▼"}
        </button>
      </div>

      {open && (
        <div className="combobox-menu">
          {models.length === 0 ? (
            <div className="combobox-empty muted">
              No discovered models cached. Click Refresh or type a custom model ID.
            </div>
          ) : filtered.length === 0 ? (
            <div className="combobox-empty muted">
              No match for &quot;{filter}&quot; — press Enter/blur to use custom ID.
            </div>
          ) : (
            filtered.slice(0, 120).map((m, idx) => {
              const isSelected = m.id === value;
              const isHighlighted = idx === activeIndex;
              return (
                <button
                  key={m.id}
                  type="button"
                  className={`combobox-item ${isHighlighted ? "highlighted" : ""} ${isSelected ? "selected" : ""}`}
                  onMouseEnter={() => setActiveIndex(idx)}
                  onMouseDown={(e) => {
                    e.preventDefault();
                    selectModel(m.id);
                  }}
                >
                  <div className="combobox-item-main">
                    <span className="mono">{m.id}</span>
                    {m.name !== m.id && <span className="muted combobox-item-name">{m.name}</span>}
                  </div>
                  {m.context_length ? (
                    <span className="mono muted" style={{ fontSize: 10.5 }}>
                      {Math.round(m.context_length / 1000)}k
                    </span>
                  ) : null}
                </button>
              );
            })
          )}
        </div>
      )}
    </div>
  );
}
