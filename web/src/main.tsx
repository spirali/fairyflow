import { StrictMode } from "react";
import { createRoot } from "react-dom/client";
import { EditorShell } from "./app/EditorShell";
import { connect, takeSecret } from "./connection/client";
import { PresentApp, PresentNoKey } from "./present/PresentApp";
import "./styles/tokens.css";

const secret = takeSecret();
const root = createRoot(document.getElementById("root")!);
if (new URLSearchParams(location.search).get("view") === "present") {
  // "Present from here" (feature 013): only the slide, from its own socket.
  root.render(<StrictMode>{secret ? <PresentApp secret={secret} /> : <PresentNoKey />}</StrictMode>);
} else {
  root.render(
    <StrictMode>
      <EditorShell />
    </StrictMode>,
  );
  if (secret) connect(secret);
}
