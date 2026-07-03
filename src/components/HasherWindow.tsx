import { useRef, useState, type PointerEvent } from "react";
import { calculateWatchDogsHashes } from "../hashService";
import type { WatchDogsHashResult } from "../types";

interface HasherWindowProps {
  onClose: () => void;
}

interface WindowPosition {
  x: number;
  y: number;
}

interface DragState {
  pointerId: number;
  offsetX: number;
  offsetY: number;
}

export function HasherWindow({ onClose }: HasherWindowProps) {
  const [input, setInput] = useState("");
  const [result, setResult] = useState<WatchDogsHashResult | null>(null);
  const [error, setError] = useState<string | null>(null);
  const [copiedLabel, setCopiedLabel] = useState<string | null>(null);
  const [isHashing, setIsHashing] = useState(false);
  const [position, setPosition] = useState<WindowPosition>({ x: 390, y: 86 });
  const dragState = useRef<DragState | null>(null);

  async function handleHash() {
    setError(null);
    setCopiedLabel(null);

    if (input.length === 0) {
      setResult(null);
      return;
    }

    setIsHashing(true);
    try {
      setResult(await calculateWatchDogsHashes(input));
    } catch (hashError) {
      setResult(null);
      setError(hashError instanceof Error ? hashError.message : String(hashError));
    } finally {
      setIsHashing(false);
    }
  }

  async function copyValue(label: string, value: string) {
    try {
      if (!navigator.clipboard) {
        throw new Error("Clipboard API is not available.");
      }
      await navigator.clipboard.writeText(value);
      setCopiedLabel(label);
      setError(null);
    } catch (copyError) {
      setCopiedLabel(null);
      setError(copyError instanceof Error ? copyError.message : String(copyError));
    }
  }

  function startDrag(event: PointerEvent<HTMLDivElement>) {
    dragState.current = {
      pointerId: event.pointerId,
      offsetX: event.clientX - position.x,
      offsetY: event.clientY - position.y,
    };
    event.currentTarget.setPointerCapture(event.pointerId);
  }

  function moveDrag(event: PointerEvent<HTMLDivElement>) {
    const drag = dragState.current;
    if (!drag || drag.pointerId !== event.pointerId) {
      return;
    }

    setPosition({
      x: Math.max(8, event.clientX - drag.offsetX),
      y: Math.max(42, event.clientY - drag.offsetY),
    });
  }

  function stopDrag(event: PointerEvent<HTMLDivElement>) {
    if (dragState.current?.pointerId === event.pointerId) {
      dragState.current = null;
      event.currentTarget.releasePointerCapture(event.pointerId);
    }
  }

  const rows = result
    ? [
        ["XML BinHex Default", result.xml_bin_hex],
        ["CRC32 Big Endian", result.crc32_big_endian],
        ["CRC32 Little Endian", result.crc32_little_endian],
        ["FNV32 WD1 Big Endian", result.fnv32_wd1_big_endian],
        ["FNV32 WD1 Little Endian", result.fnv32_wd1_little_endian],
      ]
    : [];

  return (
    <section className="hasher-window" style={{ left: position.x, top: position.y }}>
      <div
        className="hasher-titlebar"
        onPointerDown={startDrag}
        onPointerMove={moveDrag}
        onPointerUp={stopDrag}
        onPointerCancel={stopDrag}
      >
        <h2>Hasher</h2>
        <button
          className="hasher-close"
          onClick={onClose}
          onPointerDown={(event) => event.stopPropagation()}
          title="Close hasher"
        >
          X
        </button>
      </div>

      <div className="hasher-body">
        <label className="hasher-input-row">
          <span>Input</span>
          <input
            value={input}
            onChange={(event) => {
              setInput(event.target.value);
              setResult(null);
              setCopiedLabel(null);
              setError(null);
            }}
            onKeyDown={(event) => {
              if (event.key === "Enter") {
                void handleHash();
              }
            }}
            placeholder="Enter string to hash"
          />
        </label>

        <div className="hasher-actions">
          <button onClick={handleHash} disabled={isHashing}>
            {isHashing ? "Hashing..." : "Hash"}
          </button>
          <span>XML BinHex Default = CRC32 Big Endian</span>
        </div>

        {input.length === 0 ? <div className="hasher-empty">Enter string to hash.</div> : null}

        {rows.length > 0 ? (
          <div className="hash-results">
            {rows.map(([label, value]) => (
              <div className="hash-result-row" key={label}>
                <span>{label}</span>
                <strong>{value}</strong>
                <button onClick={() => void copyValue(label, value)}>Copy</button>
              </div>
            ))}
          </div>
        ) : null}

        {copiedLabel ? <div className="hasher-status">Copied {copiedLabel}.</div> : null}
        {error ? <div className="hasher-error">{error}</div> : null}
      </div>
    </section>
  );
}
