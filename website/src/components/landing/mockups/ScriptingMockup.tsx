// Mimics the Protide scripts tab: accordion sections for the pre request, post response and tests scripts
import { tint } from "../../../lib/theme";
import { Check, ChevronDown, ChevronLeft, ChevronRight } from "../icons";
import { C, NumberedLines, type Tok } from "./code";

const DIVIDER = tint("var(--color-border)", 50);

const PRE_SCRIPT: Tok[][] = [
  [
    ["request", C.fn],
    ["."],
    ["setHeader", C.kw],
    ["("],
    ['"X-Trace-Id"', C.str],
    [", env."],
    ["get", C.kw],
    ["("],
    ['"trace_id"', C.str],
    ["));"],
  ],
];

const POST_SCRIPT: Tok[][] = [
  [["const", C.kw], [" body = response."], ["json", C.fn], ["();"]],
  [[""]],
  [["env", C.fn], ["."], ["set", C.kw], ["("], ['"user_id"', C.str], [", body."], ["id", C.fn], [");"]],
  [
    ["env", C.fn],
    ["."],
    ["set", C.kw],
    ["("],
    ['"token"', C.str],
    [", body."],
    ["access_token", C.fn],
    [");"],
  ],
];

const TESTS: Tok[][] = [
  [["expect", C.fn], ["(response."], ["status", C.fn], [")."], ["toBe", C.kw], ["("], ["200", C.str], [");"]],
  [
    ["expect", C.fn],
    ["(response."],
    ["json", C.fn],
    ["()."],
    ["role", C.fn],
    [")."],
    ["toBe", C.kw],
    ["("],
    ['"admin"', C.str],
    [");"],
  ],
  [["expect", C.fn], ["(response."], ["time", C.fn], [")."], ["toBeLessThan", C.kw], ["("], ["500", C.str], [");"]],
];

function SectionRow({
  icon,
  iconColor,
  title,
  hint,
}: {
  icon: React.ReactNode;
  iconColor: string;
  title: string;
  hint: string;
}) {
  return (
    <div
      className="flex h-9 w-full cursor-default items-center gap-2 border-b px-3"
      style={{ borderColor: DIVIDER }}
    >
      <ChevronDown size={10} style={{ color: "var(--color-text-muted)" }} />
      <div
        className="flex h-[18px] w-[18px] shrink-0 items-center justify-center"
        style={{ background: tint(iconColor, 15) }}
      >
        {icon}
      </div>
      <span className="text-[12px] font-semibold text-[var(--color-text-primary)]">{title}</span>
      <span className="text-[10px] text-[var(--color-text-muted)]">{hint}</span>
    </div>
  );
}

function Editor({ lines }: { lines: Tok[][] }) {
  return (
    <div className="border-b px-3 py-3 leading-5" style={{ borderColor: DIVIDER }}>
      <NumberedLines lines={lines} />
    </div>
  );
}

export default function ScriptingMockup() {
  const post = "var(--color-method-post)";
  const ok = "var(--color-status-2xx)";
  const accent = "var(--color-accent)";

  return (
    <div className="overflow-hidden border border-[var(--color-border)] bg-[var(--color-bg-secondary)] font-mono text-xs shadow-2xl">
      <SectionRow
        icon={<ChevronRight size={9} style={{ color: post }} />}
        iconColor={post}
        title="Pre Script"
        hint="Runs before sending the request"
      />
      <Editor lines={PRE_SCRIPT} />

      <SectionRow
        icon={<ChevronLeft size={9} style={{ color: ok }} />}
        iconColor={ok}
        title="Post Script"
        hint="Runs after receiving response"
      />
      <Editor lines={POST_SCRIPT} />

      <SectionRow
        icon={<Check size={9} style={{ color: accent }} />}
        iconColor={accent}
        title="Tests"
        hint="Test assertions using expect()"
      />
      <Editor lines={TESTS} />
    </div>
  );
}
