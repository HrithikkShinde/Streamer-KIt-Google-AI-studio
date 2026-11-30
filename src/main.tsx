import React from "react";
import ReactDOM from "react-dom/client";
import App from "./App";
import ChatOverlayWindow from "./components/ChatOverlayWindow";
import "./index.css";

const params = new URLSearchParams(window.location.search);
const isChatOverlay = params.get("view") === "chat-overlay";

ReactDOM.createRoot(document.getElementById("root") as HTMLElement).render(
  <React.StrictMode>
    {isChatOverlay ? <ChatOverlayWindow /> : <App />}
  </React.StrictMode>
);
