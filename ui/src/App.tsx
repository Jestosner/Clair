import { CompanionView } from "./components/CompanionView";
import { OcrOverlayView } from "./components/OcrOverlayView";
import { PopupView } from "./components/PopupView";

export function App() {
  const params = new URLSearchParams(window.location.search);
  const windowKind = params.get("window");

  if (windowKind === "ocr") {
    return <OcrOverlayView />;
  }
  return windowKind === "popup" ? <PopupView /> : <CompanionView />;
}

export default App;
