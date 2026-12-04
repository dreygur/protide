import { animDelay, ArrowList, SectionHeader } from "./shared";
import { ChevronDown, ChevronRight, File, FolderClosed, FolderOpen, Plus } from "./icons";

type Row =
  | { type: "folder"; depth: number; name: string; open: boolean }
  | { type: "file"; depth: number; name: string; label: string; color: string; selected?: boolean };

const file = (name: string, label: string, color: string, selected = false): Row => ({
  type: "file",
  depth: 1,
  name,
  label,
  color,
  selected,
});
const folder = (name: string, open: boolean): Row => ({ type: "folder", depth: 0, name, open });

const ROWS: Row[] = [
  folder("auth", false),
  folder("graphql", true),
  file("viewer", "GQL", "var(--color-proto-graphql)"),
  folder("grpc", true),
  file("employees", "GRPC", "var(--color-proto-grpc)"),
  folder("realtime", true),
  file("chat room", "SIO", "var(--color-proto-sio)"),
  file("live feed", "WS", "var(--color-proto-ws)"),
  folder("trpc", true),
  file("procedures", "TRPC", "var(--color-proto-trpc)"),
  folder("users", true),
  file("delete user", "DEL", "var(--color-method-delete)"),
  file("get user", "GET", "var(--color-method-get)", true),
  file("list users", "GET", "var(--color-method-get)"),
  file("update user", "PATCH", "var(--color-method-patch)"),
];

const POINTS = [
  "Folders are collections: open any folder as a workspace",
  "Commit and diff requests in Git like any other code",
  "Environment variables with {{variable}} substitution",
  "Config per environment: development, production, or your own",
  "Import from Postman, Bruno, OpenAPI, or cURL commands",
];

const MUTED = { color: "var(--color-text-secondary)", flexShrink: 0 };

function TreeRow({ row }: { row: Row }) {
  const selected = row.type === "file" && row.selected;

  return (
    <div
      className="relative flex h-6 w-full items-center gap-1.5"
      style={{
        paddingLeft: 10 + row.depth * 16,
        background: selected ? "var(--color-bg-tertiary)" : "transparent",
        boxShadow: selected ? "inset 2px 0 var(--color-accent)" : undefined,
      }}
    >
      {row.depth > 0 && (
        <span className="absolute top-0 h-full w-px bg-[var(--color-border)]" style={{ left: 15 }} />
      )}
      {row.type === "folder" ? (
        <>
          {row.open ? (
            <ChevronDown size={10} style={MUTED} />
          ) : (
            <ChevronRight size={10} style={MUTED} />
          )}
          {row.open ? <FolderOpen size={13} style={MUTED} /> : <FolderClosed size={13} style={MUTED} />}
          <span className="text-[12px] font-semibold text-[var(--color-text-primary)]">
            {row.name}
          </span>
        </>
      ) : (
        <>
          <File size={13} style={{ color: "var(--color-accent)", flexShrink: 0 }} />
          <span className="w-9 shrink-0 text-[10px] font-semibold" style={{ color: row.color }}>
            {row.label}
          </span>
          <span className="truncate text-[12px] text-[var(--color-text-primary)]">{row.name}</span>
        </>
      )}
    </div>
  );
}

export default function Collections() {
  return (
    <section className="px-6 py-24">
      <div className="mx-auto max-w-6xl">
        <div className="grid grid-cols-1 items-center gap-16 lg:grid-cols-2">
          <div
            data-animate
            className="order-2 lg:order-1"
            style={animDelay(100)}
          >
            <div
              className="overflow-hidden border font-mono text-xs shadow-2xl"
              style={{
                borderColor: "var(--color-border)",
                background: "var(--color-bg-secondary)",
              }}
            >
              <div
                className="flex h-8 items-center justify-between border-b bg-[var(--color-bg-primary)] px-3"
                style={{ borderColor: "var(--color-border)" }}
              >
                <span className="text-[12px] font-semibold text-[var(--color-text-primary)]">
                  api-tests
                </span>
                <div className="flex items-center gap-3 text-[var(--color-text-secondary)]">
                  <Plus size={13} />
                  <span className="text-[12px] leading-none">⋯</span>
                </div>
              </div>

              <div className="bg-[var(--color-bg-primary)] py-1 leading-none">
                {ROWS.map((row) => (
                  <TreeRow key={`${row.depth}-${row.name}`} row={row} />
                ))}
              </div>

              <div
                className="flex items-center gap-1.5 border-t bg-[var(--color-bg-secondary)] px-3 py-1.5 text-[11px] text-[var(--color-text-secondary)]"
                style={{ borderColor: "var(--color-border)" }}
              >
                <span className="h-1.5 w-1.5" style={{ background: "var(--color-accent)" }} />
                Development
              </div>
            </div>
          </div>

          <div className="order-1 lg:order-2">
            <SectionHeader
              title="Collections that live in your filesystem"
              subtitle="No proprietary formats, no cloud lock in. Your requests are plain .http files in folders."
              align="left"
              label="Collections"
            />
            <ArrowList items={POINTS} />
          </div>
        </div>
      </div>
    </section>
  );
}
