import { useCallback, useEffect, useState } from "react";

import { clairApi } from "../lib/api";
import type { OcrPreviewPayload } from "../types/clair";

interface DragBox {
  startX: number;
  startY: number;
  endX: number;
  endY: number;
}

export function OcrOverlayView() {
  const [preview, setPreview] = useState<OcrPreviewPayload | null>(null);
  const [drag, setDrag] = useState<DragBox | null>(null);
  const [submitting, setSubmitting] = useState(false);

  const loadScreenshot = useCallback(() => {
    setDrag(null);
    setSubmitting(false);
    void clairApi
      .getOcrScreenshot()
      .then((payload) => {
        setPreview(payload);
      })
      .catch(() => {});
  }, []);

  useEffect(() => {
    loadScreenshot();
    const unlistenPromise = clairApi
      .onOcrSessionReady(() => {
        loadScreenshot();
      })
      .catch(() => () => {});

    const onKeyDown = (e: KeyboardEvent) => {
      if (e.key === "Escape") {
        e.preventDefault();
        void clairApi.cancelScreenOcr();
      }
    };
    window.addEventListener("keydown", onKeyDown);

    return () => {
      window.removeEventListener("keydown", onKeyDown);
      void unlistenPromise.then((unlisten) => unlisten());
    };
  }, [loadScreenshot]);

  const rect = drag
    ? {
        left: Math.min(drag.startX, drag.endX),
        top: Math.min(drag.startY, drag.endY),
        width: Math.abs(drag.endX - drag.startX),
        height: Math.abs(drag.endY - drag.startY),
      }
    : null;

  const handleMouseDown = (e: React.MouseEvent<HTMLDivElement>) => {
    if (submitting) return;
    if (e.button === 2) {
      e.preventDefault();
      void clairApi.cancelScreenOcr();
      return;
    }
    if (e.button !== 0) return;
    setDrag({
      startX: e.clientX,
      startY: e.clientY,
      endX: e.clientX,
      endY: e.clientY,
    });
  };

  const handleMouseMove = (e: React.MouseEvent<HTMLDivElement>) => {
    if (!drag || submitting) return;
    setDrag((prev) => (prev ? { ...prev, endX: e.clientX, endY: e.clientY } : null));
  };

  const handleMouseUp = () => {
    if (!drag || submitting) return;
    const left = Math.min(drag.startX, drag.endX);
    const top = Math.min(drag.startY, drag.endY);
    const width = Math.abs(drag.endX - drag.startX);
    const height = Math.abs(drag.endY - drag.startY);
    const vw = Math.max(1, window.innerWidth);
    const vh = Math.max(1, window.innerHeight);

    setSubmitting(true);
    setDrag(null);
    void clairApi
      .submitOcrRegion(left / vw, top / vh, width / vw, height / vh)
      .catch(() => {
        void clairApi.cancelScreenOcr();
      });
  };

  const physicalW =
    rect && preview ? Math.round((rect.width / Math.max(1, window.innerWidth)) * preview.width) : 0;
  const physicalH =
    rect && preview
      ? Math.round((rect.height / Math.max(1, window.innerHeight)) * preview.height)
      : 0;

  return (
    <div
      onMouseDown={handleMouseDown}
      onMouseMove={handleMouseMove}
      onMouseUp={handleMouseUp}
      onContextMenu={(e) => {
        e.preventDefault();
        void clairApi.cancelScreenOcr();
      }}
      className="relative h-screen w-screen cursor-crosshair overflow-hidden bg-[#0f1117] select-none"
    >
      {/* Frozen crisp monitor screenshot */}
      {preview && (
        <img
          src={preview.dataUrl}
          alt=""
          draggable={false}
          className="pointer-events-none h-full w-full object-fill"
        />
      )}

      {/* Translucent dim veil with a bright spotlight cutout over the selected rectangle */}
      {rect && rect.width > 2 && rect.height > 2 ? (
        <div
          className="pointer-events-none fixed rounded-[4px] border-2 border-[#6d54f0]"
          style={{
            left: `${rect.left}px`,
            top: `${rect.top}px`,
            width: `${rect.width}px`,
            height: `${rect.height}px`,
            boxShadow: "0 0 0 9999px rgba(15, 17, 23, 0.45)",
          }}
        >
          <span className="absolute -top-[24px] left-0 rounded-[5px] bg-[#151821]/95 px-[7px] py-[2px] font-mono text-[10px] font-medium text-[#f4f2ec] shadow">
            {physicalW} × {physicalH}
          </span>
        </div>
      ) : (
        <div className="pointer-events-none fixed inset-0 bg-[#0f1117]/40" />
      )}

      {/* Top instruction pill */}
      <div className="pointer-events-none fixed top-[18px] left-1/2 -translate-x-1/2 rounded-full border border-[#353947] bg-[#151821]/92 px-[16px] py-[7px] text-[12px] font-medium text-[#f4f2ec] shadow-lg backdrop-blur-sm">
        <span className="mr-[8px] inline-block size-[7px] rounded-full bg-[#6d54f0] align-middle" />
        Drag over any unselectable text to translate ·{" "}
        <span className="text-[#9a9589]">Esc or right-click to cancel</span>
      </div>
    </div>
  );
}
