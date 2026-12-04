// Mimics the Protide mock server dock: toolbar + route rows + the recorder
import { METHOD_COLORS, tint } from "../../../lib/theme";
import { ArrowRight } from "../icons";

const ROUTES = [
  { method: "GET", path: "/api/users", status: 200 },
  { method: "POST", path: "/api/auth/login", status: 201 },
  { method: "GET", path: "/api/users/*", status: 200 },
  { method: "PUT", path: "/api/users/*", status: 200 },
  { method: "DELETE", path: "/api/users/*", status: 204 },
];

const PROXY = { method: "ANY", path: "/api/*", target: "https://api.example.com" };

const STOP = "var(--color-status-4xx)";

const statusColor = (status: number) =>
  status < 300
    ? "var(--color-status-2xx)"
    : status < 400
      ? "var(--color-status-3xx)"
      : "var(--color-status-4xx)";

function RouteRow({
  method,
  path,
  badge,
  badgeBg,
}: {
  method: string;
  path: string;
  badge: React.ReactNode;
  badgeBg: string;
}) {
  return (
    <div className="flex h-[30px] items-center gap-2 border border-[var(--color-border)] bg-[var(--color-bg-secondary)] pl-2 pr-1">
      <span
        className="min-w-[52px] text-[11px] font-semibold"
        style={{ color: METHOD_COLORS[method] ?? "var(--color-text-secondary)" }}
      >
        {method}
      </span>
      <span className="min-w-0 flex-1 truncate text-[var(--color-text-primary)]">{path}</span>
      <span
        className="flex shrink-0 items-center gap-1 px-1.5 py-px text-[11px]"
        style={{ background: badgeBg, color: "var(--color-bg-primary)" }}
      >
        {badge}
      </span>
      <span className="flex h-[22px] w-[22px] shrink-0 cursor-default items-center justify-center text-[var(--color-text-muted)]">
        ×
      </span>
    </div>
  );
}

export default function MockServerMockup() {
  return (
    <div className="overflow-hidden border border-[var(--color-border)] bg-[var(--color-bg-primary)] font-mono text-xs shadow-2xl">
      <div className="flex h-9 items-center gap-2 border-b border-[var(--color-border)] px-3">
        <span className="font-sans text-[12px] font-semibold text-[var(--color-text-primary)]">
          Mock Server
        </span>
        <div className="h-3.5 w-px bg-[var(--color-border)]" />
        <div className="h-2 w-2" style={{ background: "var(--color-status-2xx)" }} />
        <span className="text-[11px] text-[var(--color-text-secondary)]">http://127.0.0.1:8080</span>
        <div className="flex-1" />
        <div
          className="flex h-6 cursor-default items-center border px-3 font-sans text-[12px]"
          style={{ borderColor: tint(STOP, 50), color: STOP }}
        >
          Stop
        </div>
      </div>

      <div className="flex flex-col gap-1.5 p-3">
        {ROUTES.map((route) => (
          <RouteRow
            key={`${route.method} ${route.path}`}
            method={route.method}
            path={route.path}
            badge={route.status}
            badgeBg={statusColor(route.status)}
          />
        ))}
        <RouteRow
          method={PROXY.method}
          path={PROXY.path}
          badge={
            <>
              <ArrowRight size={9} />
              {PROXY.target}
            </>
          }
          badgeBg="var(--color-accent)"
        />
      </div>

      <div className="flex items-center gap-2 border-t border-[var(--color-border)] px-3 py-2">
        <span className="text-[10px] font-semibold text-[var(--color-text-muted)]">
          RECORD TARGET
        </span>
        <span className="min-w-0 flex-1 truncate text-[var(--color-text-secondary)]">
          https://api.example.com
        </span>
        <span
          className="flex h-[18px] shrink-0 items-center gap-1 border px-1.5 text-[10px] font-semibold"
          style={{ borderColor: tint(STOP, 50), background: tint(STOP, 10), color: STOP }}
        >
          <span className="h-[5px] w-[5px] animate-pulse rounded-full" style={{ background: STOP }} />
          REC
        </span>
      </div>
    </div>
  );
}
