import { useState } from "react";
import type { SessionCommand, SessionState } from "../types";
import { PillButton, RoundButton, icons } from "./Buttons";

export function ActionBar({ state, canStart, onCommand }: { state: SessionState; canStart: boolean; onCommand: (c: SessionCommand) => void }) {
  // The state the question was asked in: it lapses once the session moves on
  // (stopped, discarded, auto-paused), so it's never asked about the wrong one.
  const [askedIn, setAskedIn] = useState<SessionState | null>(null);
  const setDiscarding = (ask: boolean) => setAskedIn(ask ? state : null);

  if (askedIn === state && state !== "idle") {
    return (
      <div className="discard">
        <p>{state === "stopped" ? "Delete this session from history?" : "Discard this session? It won\u2019t be saved."}</p>
        <div className="actions">
          <PillButton tone="neutral" icon={null} onClick={() => setDiscarding(false)} autoFocus>
            Keep
          </PillButton>
          <PillButton
            tone="danger"
            icon={icons.trash}
            onClick={() => {
              setDiscarding(false);
              onCommand("discard");
            }}
          >
            Discard
          </PillButton>
        </div>
      </div>
    );
  }

  const discard = (
    <RoundButton label="Discard session" onClick={() => setDiscarding(true)}>
      {icons.trash}
    </RoundButton>
  );
  switch (state) {
    case "idle":
      return (
        <PillButton tone="start" icon={icons.start} disabled={!canStart} onClick={() => onCommand("start")}>
          Start Analyzing
        </PillButton>
      );
    case "recording":
    case "paused":
      return (
        <div className="actions">
          {state === "recording" ? (
            <RoundButton label="Pause" onClick={() => onCommand("pause")}>{icons.pause}</RoundButton>
          ) : (
            <RoundButton label="Resume" disabled={!canStart} onClick={() => onCommand("resume")}>{icons.resume}</RoundButton>
          )}
          <PillButton tone="stop" icon={icons.stop} onClick={() => onCommand("stop")}>
            Stop
          </PillButton>
          {discard}
        </div>
      );
    case "stopped":
      return (
        <div className="actions">
          <PillButton tone="start" icon={icons.restart} disabled={!canStart} onClick={() => onCommand("new")}>
            Start New Session
          </PillButton>
          {discard}
        </div>
      );
  }
}
