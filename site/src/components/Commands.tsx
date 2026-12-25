import { useState } from "react";
import { COMMANDS } from "../data";
import { Cursor, Pane, Prompt, Reveal, Title } from "./ui";

const ROMAN = ["I", "II", "III", "IV", "V", "VI", "VII", "VIII", "IX", "X"];

function Tablet({ from, current, pick }: { from: number; current: number; pick: (i: number) => void }) {
  return (
    <ol
      start={from + 1}
      className="rounded-t-[9rem] rounded-b-md border border-line bg-card px-4 pt-20 pb-6 sm:rounded-t-[14rem] sm:px-8 sm:pt-28"
    >
      {COMMANDS.slice(from, from + 5).map(({ name, does }, k) => {
        const i = from + k;
        return (
          <li key={name} className="border-t border-line first:border-t-0">
            <button
              type="button"
              aria-pressed={i === current}
              onClick={() => pick(i)}
              className="group flex min-h-16 w-full items-center gap-4 text-left text-body transition-colors hover:text-ink aria-pressed:text-accent"
            >
              <span className="w-12 shrink-0 text-right font-display text-2xl">{ROMAN[i]}</span>
              <span className="py-3 transition-transform duration-200 ease-rise group-hover:translate-x-1">
                <span className="block font-mono font-medium text-ink group-aria-pressed:text-accent">{name}</span>
                <span className="text-[15px] text-body">{does}</span>
              </span>
            </button>
          </li>
        );
      })}
    </ol>
  );
}

export function Commands() {
  const [current, setCurrent] = useState(4);
  const { cmd, out } = COMMANDS[current];
  return (
    <section id="cli" className="border-t border-line py-24 lg:py-32">
      <div className="mx-auto max-w-6xl px-5">
        <Reveal className="max-w-3xl">
          <Prompt cmd="exodus help" />
          <Title>
            The ten commands <span className="text-accent">of the CLI</span>
          </Title>
          <p className="mt-6 max-w-xl text-lg leading-relaxed">
            Exodus is a command-line tool too. Type <code className="font-mono text-base text-ink">exodus</code> in any terminal, or call it from a
            script or an agent, and it controls the window you have open. Pick a command to see what it does.
          </p>
        </Reveal>
        <div className="sticky top-3 z-10 mt-12">
          <Pane title="your terminal" right={<span className="pr-3 text-xs">add --json for scripts</span>} className="shadow-pop">
            <div aria-live="polite" className="h-52 overflow-auto p-4 leading-6">
              <p className="break-words text-ink">
                <span className="text-accent">❯</span> {cmd}
              </p>
              <pre key={cmd} className="mt-1 animate-line whitespace-pre-wrap">
                {out}
              </pre>
              <Cursor />
            </div>
          </Pane>
        </div>
        <Reveal className="mt-6 grid gap-6 md:grid-cols-2">
          <Tablet from={0} current={current} pick={setCurrent} />
          <Tablet from={5} current={current} pick={setCurrent} />
        </Reveal>
      </div>
    </section>
  );
}
