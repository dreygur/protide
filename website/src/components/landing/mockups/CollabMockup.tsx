// Mimics the Protide collaboration flyout (w=260px, accent border)
import { tint } from "../../../lib/theme";
import { Copy, Network } from "../icons";

const ACCENT = "var(--color-accent)";
const PEERS = [
  { initials: "AL", name: "alex-macbook" },
  { initials: "SW", name: "sara-workstation" },
];

function Divider() {
  return <div className="h-px w-full" style={{ background: tint(ACCENT, 20) }} />;
}

function SectionLabel({ children }: { children: string }) {
  return <div className="text-[9px] font-semibold text-[var(--color-text-muted)]">{children}</div>;
}

function Section({ children, className = "" }: { children: React.ReactNode; className?: string }) {
  return <div className={`flex flex-col gap-1.5 px-3 py-2.5 ${className}`}>{children}</div>;
}

function FlyoutButton({ children, style }: { children: string; style?: React.CSSProperties }) {
  return (
    <div
      className="flex h-[26px] flex-1 cursor-default items-center justify-center border border-[var(--color-border)] text-[10px] text-[var(--color-text-secondary)]"
      style={style}
    >
      {children}
    </div>
  );
}

export default function CollabMockup() {
  return (
    <div
      className="mx-auto overflow-hidden font-mono text-xs shadow-2xl"
      style={{
        border: `1px solid ${ACCENT}`,
        background: "var(--color-bg-elevated)",
        maxWidth: 260,
      }}
    >
      <div
        className="flex h-8 items-center gap-1.5 border-b bg-[var(--color-bg-primary)] px-3"
        style={{ borderColor: tint(ACCENT, 30) }}
      >
        <Network size={12} style={{ color: ACCENT }} />
        <span className="text-[11px] font-semibold text-[var(--color-text-primary)]">
          Collaboration
        </span>
        <div className="flex-1" />
        <div
          className="border px-[5px] py-px text-[9px]"
          style={{ background: tint(ACCENT, 12), borderColor: tint(ACCENT, 25), color: ACCENT }}
        >
          2 peers
        </div>
        <div
          className="flex h-[18px] cursor-default items-center border px-1.5 text-[9px] font-semibold"
          style={{ borderColor: tint(ACCENT, 35), color: ACCENT }}
        >
          Turn off
        </div>
      </div>

      <Section>
        <SectionLabel>YOUR CODE</SectionLabel>
        <div
          className="flex h-10 w-full items-center justify-center border bg-[var(--color-bg-primary)]"
          style={{ borderColor: tint(ACCENT, 30) }}
        >
          <span className="text-[13px] font-bold" style={{ color: ACCENT }}>
            amber-otter-river-tiger-482
          </span>
        </div>
        <div
          className="flex h-[26px] w-full cursor-default items-center justify-center gap-1.5 border"
          style={{ background: tint(ACCENT, 12), borderColor: tint(ACCENT, 30), color: ACCENT }}
        >
          <Copy size={10} />
          <span className="text-[10px] font-semibold">Copy Code</span>
        </div>
      </Section>

      <Divider />

      <Section>
        <SectionLabel>JOIN PEER</SectionLabel>
        <div className="flex h-6 items-center border border-[var(--color-border)] bg-[var(--color-bg-primary)] px-2 text-[11px] text-[var(--color-text-muted)]">
          amber otter river tiger 482
        </div>
        <div className="flex gap-1.5">
          <FlyoutButton>Paste &amp; Join</FlyoutButton>
          <FlyoutButton
            style={{
              borderColor: ACCENT,
              color: ACCENT,
              background: tint(ACCENT, 12),
              fontWeight: 600,
            }}
          >
            Connect
          </FlyoutButton>
        </div>
        <div className="flex h-6 cursor-default items-center justify-center text-[11px] text-[var(--color-text-secondary)]">
          Reset sync group
        </div>
      </Section>

      <Divider />

      <Section>
        <SectionLabel>SYNC FOLDER</SectionLabel>
        <div className="text-[10px] text-[var(--color-text-primary)]">~/Dropbox/api-tests</div>
        <div className="flex gap-1.5">
          <div className="flex h-[26px] cursor-default items-center border border-[var(--color-border)] px-2.5 text-[10px] text-[var(--color-text-primary)]">
            Change Folder
          </div>
          <div className="flex h-[26px] cursor-default items-center px-2.5 text-[10px] text-[var(--color-text-secondary)]">
            Stop
          </div>
        </div>
      </Section>

      <Divider />

      <Section className="gap-1">
        <SectionLabel>CONNECTED PEERS</SectionLabel>
        {PEERS.map((peer) => (
          <div key={peer.name} className="flex h-[22px] w-full items-center gap-1.5">
            <div
              className="flex h-4 w-4 shrink-0 items-center justify-center"
              style={{ background: tint(ACCENT, 15) }}
            >
              <span className="text-[7px] font-bold" style={{ color: ACCENT }}>
                {peer.initials}
              </span>
            </div>
            <span className="flex-1 text-[11px] text-[var(--color-text-primary)]">{peer.name}</span>
            <div
              className="h-[5px] w-[5px] rounded-full"
              style={{ background: "var(--color-status-2xx)" }}
            />
          </div>
        ))}
      </Section>
    </div>
  );
}
