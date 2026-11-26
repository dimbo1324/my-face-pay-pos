import { StrictMode } from "react";
import { createRoot } from "react-dom/client";
import { App } from "@/app/App";

const ROOT_ELEMENT_ID = "root";

export function mountApp(): void {
  const container = document.getElementById(ROOT_ELEMENT_ID);

  if (!container) {
    throw new Error(`Root container #${ROOT_ELEMENT_ID} was not found.`);
  }

  createRoot(container).render(
    <StrictMode>
      <App />
    </StrictMode>,
  );
}
