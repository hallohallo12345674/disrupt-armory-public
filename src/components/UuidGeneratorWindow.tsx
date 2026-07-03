import { useRef, useState, type PointerEvent } from "react";
import { generateArchetypeUuidV4 } from "../viewModel";

interface UuidGeneratorWindowProps {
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

export function UuidGeneratorWindow({ onClose }: UuidGeneratorWindowProps) {
  const [uuid, setUuid] = useState<string | null>(null);
  const [error, setError] = useState<string | null>(null);
  const [copied, setCopied] = useState(false);
  const [position, setPosition] = useState<WindowPosition>({ x: 440, y: 110 });
  const dragState = useRef<DragState | null>(null);

  function handleGenerate() {
    setError(null);
    setCopied(false);
    setUuid(generateArchetypeUuidV4());
  }

  async function copyUuid() {
    if (!uuid) {
      return;
    }

    try {
      if (!navigator.clipboard) {
        throw new Error("Clipboard API is not available.");
      }
      await navigator.clipboard.writeText(uuid);
      setCopied(true);
      setError(null);
    } catch (copyError) {
      setCopied(false);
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

  return (
    <section className="hasher-window" style={{ left: position.x, top: position.y }}>
      <div
        className="hasher-titlebar"
        onPointerDown={startDrag}
        onPointerMove={moveDrag}
        onPointerUp={stopDrag}
        onPointerCancel={stopDrag}
      >
        <h2>UUID Generator</h2>
        <button
          className="hasher-close"
          onClick={onClose}
          onPointerDown={(event) => event.stopPropagation()}
          title="Close UUID generator"
        >
          X
        </button>
      </div>

      <div className="hasher-body">
        <div className="hasher-actions">
          <button onClick={handleGenerate}>Generate UUID</button>
          <span>UUID v4 in Watch Dogs bracket format</span>
        </div>

        {!uuid ? <div className="hasher-empty">Click Generate UUID to create a new UUID v4.</div> : null}

        {uuid ? (
          <div className="hash-results">
            <div className="hash-result-row uuid-result-row">
              <span>UUID v4</span>
              <strong>{uuid}</strong>
              <button onClick={() => void copyUuid()}>Copy</button>
            </div>
          </div>
        ) : null}

        {copied ? <div className="hasher-status">Copied UUID.</div> : null}
        {error ? <div className="hasher-error">{error}</div> : null}
      </div>
    </section>
  );
}
