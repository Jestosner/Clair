import { lazy, Suspense } from "react";

import { ErrorBoundary } from "./components/ErrorBoundary";

const CompanionView = lazy(() =>
  import("./components/CompanionView").then((m) => ({ default: m.CompanionView })),
);
const PopupView = lazy(() =>
  import("./components/PopupView").then((m) => ({ default: m.PopupView })),
);
const OcrOverlayView = lazy(() =>
  import("./components/OcrOverlayView").then((m) => ({ default: m.OcrOverlayView })),
);

export function App() {
  const params = new URLSearchParams(window.location.search);
  const windowKind = params.get("window");

  let view = <CompanionView />;
  if (windowKind === "ocr") {
    view = <OcrOverlayView />;
  } else if (windowKind === "popup") {
    view = <PopupView />;
  }

  return (
    <ErrorBoundary>
      <Suspense fallback={<div className="h-screen w-screen bg-transparent" />}>{view}</Suspense>
    </ErrorBoundary>
  );
}

export default App;
