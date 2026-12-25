import { type ReactNode, useEffect, useRef, useState } from "react";
import { reducedMotion, useInView } from "../hooks";
import { ClaudeMark } from "./icons";
import { btnPrimary, btnSecondary, Cursor, Pane, Prompt, Reveal, Shot, Title } from "./ui";

type State = "working" | "blocked" | "done";

const G = ({ children }: { children: ReactNode }) => <span className="text-moss">{children}</span>;
const D = ({ children }: { children: ReactNode }) => <span className="text-soft">{children}</span>;

const BEFORE: ReactNode[] = [
  <b className="font-medium text-ink">› Compute the floor area of every deck</b>,
  <>
    <G>●</G> Read src/main.rs <D>15 lines</D>
  </>,
  <>
    <G>●</G> Edit src/main.rs
  </>,
  <span className="text-danger">{"  - const CUBIT: f64 = 0.45;"}</span>,
  <G>{"  + const CUBIT: f64 = 0.4572;"}</G>,
  <G>{"  + const DECKS: u8 = 3;"}</G>,
  <>
    <span className="text-accent">?</span> <b className="font-medium text-ink">Run cargo test?</b>
  </>,
];
const YES: ReactNode[] = [
  <>
    <G>●</G> Run cargo test <D>6 passed, 0 failed</D>
  </>,
  <>
    <G>●</G> Done. The ark has 9,406 m² of deck.
  </>,
];
const NO: ReactNode[] = [
  <>
    <G>●</G> Skipped the tests. The edit is ready for review.
  </>,
];

const STATES: Record<State, { chip: string; label: string; says: string }> = {
  working: { chip: "bg-muted text-body", label: "working", says: "The tab shows it is busy. Go do something else." },
  blocked: { chip: "bg-warn-bg text-warn", label: "needs you", says: "It has a question. Ctrl+Shift+J takes you to it." },
  done: { chip: "bg-moss text-page", label: "done", says: "Finished. The tab icon hops once to tell you." },
};
const ORDER: State[] = ["working", "blocked", "done"];

function useRun(active: boolean) {
  const [answer, setAnswer] = useState<"yes" | "no" | null>(null);
  const [shown, setShown] = useState(1);
  const lines = answer === null ? BEFORE : [...BEFORE, ...(answer === "yes" ? YES : NO)];
  useEffect(() => {
    if (!active || shown >= lines.length) return;
    const id = setTimeout(() => setShown((n) => n + 1), reducedMotion() ? 0 : 650);
    return () => clearTimeout(id);
  }, [active, shown, lines.length]);
  const settled = shown >= lines.length;
  const state: State = !settled ? "working" : answer === null ? "blocked" : "done";
  const replay = () => {
    setAnswer(null);
    setShown(1);
  };
  return { lines: lines.slice(0, shown), state, setAnswer, replay };
}

export function Agents() {
  const ref = useRef<HTMLDivElement>(null);
  const { lines, state, setAnswer, replay } = useRun(useInView(ref));
  const previous = state === "working" ? null : "working";

  return (
    <section id="agents" className="border-y border-line bg-card py-24 lg:py-32">
      <div className="mx-auto max-w-6xl px-5">
        <Reveal className="max-w-3xl">
          <Prompt cmd="claude" />
          <Title>
            Claude works. <span className="text-accent">You get called.</span>
          </Title>
          <p className="mt-6 max-w-xl text-lg leading-relaxed">
            Exodus knows when Claude Code is running in a tab, and whether it is working, finished or stuck on a question only you can answer.
          </p>
        </Reveal>

        <div ref={ref} className="mt-14 grid gap-5 lg:grid-cols-[2fr_3fr]">
          <ol className="flex flex-col justify-between gap-3">
            {ORDER.map((s) => (
              <li
                key={s}
                aria-current={s === state ? "step" : undefined}
                className="group flex flex-1 items-center gap-4 rounded-lg border border-transparent p-4 opacity-70 transition-[opacity,background-color,border-color] duration-300 aria-[current]:border-line aria-[current]:bg-page aria-[current]:opacity-100"
              >
                <span
                  className={`grid size-11 shrink-0 place-items-center rounded-md bg-claude text-[#1c1b18] ${s === "done" && state === "done" ? "animate-hop" : ""}`}
                >
                  <ClaudeMark />
                </span>
                <span>
                  <span className={`rounded-full px-2.5 py-1 font-mono text-xs font-medium ${STATES[s].chip}`}>{STATES[s].label}</span>
                  <span className="mt-2 block text-[15px]">{STATES[s].says}</span>
                </span>
              </li>
            ))}
          </ol>

          <Pane
            className="flex min-h-[27rem] flex-col !bg-balloon"
            title={
              <>
                <ClaudeMark className="size-4 shrink-0 text-claude" /> <span className="text-ink">Claude Code</span> <span className="max-sm:hidden">~/projects/ark</span>
              </>
            }
            right={<span className="pr-3 text-xs">a replay, not a live agent</span>}
          >
            <ol className="grow p-4 leading-7 whitespace-pre-wrap">
              {lines.map((line, i) => (
                <li key={i} className="animate-line">
                  {line}
                </li>
              ))}
              {state === "working" && (
                <li>
                  <Cursor />
                </li>
              )}
            </ol>
            <div className="flex min-h-20 flex-wrap items-center gap-3 px-4 pb-4">
              {state === "blocked" && (
                <>
                  <button type="button" className={btnPrimary} onClick={() => setAnswer("yes")}>
                    1. Yes
                  </button>
                  <button type="button" className={btnSecondary} onClick={() => setAnswer("no")}>
                    2. No
                  </button>
                </>
              )}
              {state === "done" && (
                <button type="button" className={btnSecondary} onClick={replay}>
                  Run it again
                </button>
              )}
            </div>
            <p className="overflow-x-auto border-t border-line px-4 py-3 text-xs whitespace-nowrap text-soft">
              <span className="text-accent">exodus events</span> {JSON.stringify({ event: "agent", name: "Claude Code", state, previous })}
            </p>
          </Pane>
        </div>

        <Reveal className="mt-16">
          <Shot name="activity" alt="The activity panel grouping agents in Needs you, Running and Done, with Claude Code open beside a test run" />
          <div className="mt-6 grid gap-6 sm:grid-cols-2">
            <p className="max-w-md">
              <strong className="font-semibold text-ink">One list for all of them.</strong> The activity panel groups every agent, in every session, by
              who needs you first. Codex, Gemini CLI, Copilot, OpenCode and others show up too.
            </p>
            <p className="max-w-md">
              <strong className="font-semibold text-ink">Claude can drive the window.</strong> Run{" "}
              <code className="rounded bg-muted px-1 font-mono text-sm">exodus skill install --agent claude</code> and it learns to open files, show
              results and even write you a theme.
            </p>
          </div>
        </Reveal>
      </div>
    </section>
  );
}
