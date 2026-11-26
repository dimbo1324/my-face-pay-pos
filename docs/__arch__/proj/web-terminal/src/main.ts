// -----------
// entry point
// -----------
import { App } from "./app/App.ts";

const app = new App().start();

if (["localhost", "127.0.0.1"].includes(window.location.hostname)) {
  (window as unknown as { __facepayLogTerminal?: App }).__facepayLogTerminal = app;
}
