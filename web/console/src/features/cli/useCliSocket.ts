import { useCallback, useEffect, useRef, useState } from "react";
import { createCliWebSocketUrl } from "@/api/client";
import type { CliWsClientMsg, CliWsServerMsg } from "@/api/types";
import { parseServerMessage } from "./cliBlocks";
import { WS_BACKOFF_MS } from "./cliHelpers";

export type CliSocketStatus = "connecting" | "connected" | "reconnecting" | "offline";

export interface CliSocketHandlers {
  onMessage: (msg: CliWsServerMsg) => void;
  onDisconnect: () => void;
}

export interface CliSocket {
  status: CliSocketStatus;
  retryInSecs: number | null;
  send: (msg: CliWsClientMsg) => boolean;
  reconnectNow: () => void;
}

/**
 * Keeps one `/ws/v1/cli` connection with backoff (1 → 2 → 5 → 15 s). It connects only once
 * `enabled` is true — the capabilities response sets the session cookie the upgrade requires.
 * In-flight commands are reported to `onDisconnect` and never resent.
 */
export function useCliSocket(
  wsPath: string,
  enabled: boolean,
  handlers: CliSocketHandlers,
): CliSocket {
  const [status, setStatus] = useState<CliSocketStatus>(enabled ? "connecting" : "offline");
  const [retryAt, setRetryAt] = useState<number | null>(null);
  const [now, setNow] = useState(() => Date.now());

  const wsRef = useRef<WebSocket | null>(null);
  const attemptRef = useRef(0);
  const retryNowRef = useRef<() => void>(() => {});
  const handlersRef = useRef(handlers);
  handlersRef.current = handlers;

  useEffect(() => {
    if (!enabled || typeof WebSocket === "undefined") {
      setStatus("offline");
      return;
    }

    let disposed = false;
    let timer: ReturnType<typeof setTimeout> | null = null;

    const connect = () => {
      if (disposed) return;
      setStatus(attemptRef.current === 0 ? "connecting" : "reconnecting");
      setRetryAt(null);
      const ws = new WebSocket(createCliWebSocketUrl(wsPath));
      wsRef.current = ws;

      ws.onopen = () => {
        if (disposed) return;
        attemptRef.current = 0;
        setStatus("connected");
      };

      ws.onmessage = (event) => {
        if (disposed) return;
        const msg = parseServerMessage(event.data);
        if (msg) handlersRef.current.onMessage(msg);
      };

      ws.onclose = () => {
        if (disposed) return;
        wsRef.current = null;
        handlersRef.current.onDisconnect();

        const delay =
          WS_BACKOFF_MS[Math.min(attemptRef.current, WS_BACKOFF_MS.length - 1)] ?? 15000;
        attemptRef.current += 1;
        setStatus("reconnecting");
        setRetryAt(Date.now() + delay);
        timer = setTimeout(connect, delay);
      };
    };

    retryNowRef.current = () => {
      if (disposed || wsRef.current) return;
      if (timer) clearTimeout(timer);
      attemptRef.current = 0;
      connect();
    };

    connect();

    return () => {
      disposed = true;
      if (timer) clearTimeout(timer);
      const ws = wsRef.current;
      wsRef.current = null;
      if (ws) {
        ws.close();
        handlersRef.current.onDisconnect();
      }
    };
  }, [enabled, wsPath]);

  useEffect(() => {
    if (retryAt === null) return;
    const ticker = setInterval(() => setNow(Date.now()), 250);
    return () => clearInterval(ticker);
  }, [retryAt]);

  const send = useCallback((msg: CliWsClientMsg): boolean => {
    const ws = wsRef.current;
    if (!ws || ws.readyState !== WebSocket.OPEN) return false;
    ws.send(JSON.stringify(msg));
    return true;
  }, []);

  const reconnectNow = useCallback(() => retryNowRef.current(), []);

  const retryInSecs =
    status === "reconnecting" && retryAt !== null
      ? Math.max(0, Math.ceil((retryAt - now) / 1000))
      : null;

  return { status, retryInSecs, send, reconnectNow };
}
