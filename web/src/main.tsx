import { StrictMode } from "react";
import { createRoot } from "react-dom/client";
import { EditorShell } from "./app/EditorShell";
import { connect, takeSecret } from "./connection/client";
import "./styles/tokens.css";

const secret = takeSecret();
createRoot(document.getElementById("root")!).render(
  <StrictMode>
    <EditorShell />
  </StrictMode>,
);
if (secret) connect(secret);
