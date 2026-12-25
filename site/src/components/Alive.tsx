import { useEffect, useRef, useState } from "react";
import { useInView } from "../hooks";
import { btnPrimary, Pane, Prompt, Reveal, Title } from "./ui";

const FIRST = 214;
const VISIBLE = 8;

/** Fecha a janela e a sessão segue contando: é a ideia do Rex numa brincadeira. */
export function Alive() {
  const ref = useRef<HTMLElement>(null);
  const inView = useInView(ref, false);
  const [count, setCount] = useState(FIRST);
  const [closedAt, setClosedAt] = useState<number | null>(null);
  const [away, setAway] = useState<[from: number, to: number] | null>(null);
  const open = closedAt === null;

  useEffect(() => {
    if (!inView) return;
    const id = setInterval(() => setCount((c) => c + 1), 900);
    return () => clearInterval(id);
  }, [inView]);

  const reopen = () => {
    if (closedAt !== null) setAway([closedAt, count]);
    setClosedAt(null);
  };
  const missed = away ? away[1] - away[0] : 0;

  return (
    <section ref={ref} id="alive" className="mx-auto grid max-w-6xl items-center gap-12 px-5 py-24 lg:grid-cols-[5fr_6fr] lg:py-32">
      <Reveal>
        <Prompt cmd="exit" />
        <Title>Close the window. Go on.</Title>
        <p className="mt-6 max-w-md text-lg leading-relaxed">
          Your sessions live on the Rex server, not in the app. Close Exodus, restart it, or pick the session up on another device. The process never
          notices.
        </p>
      </Reveal>
      <Reveal className="relative h-96">
        <div className="absolute inset-0 flex flex-col items-center justify-center gap-5 rounded-lg border border-dashed border-control p-6 text-center font-mono text-sm">
          <p>
            <span className="text-moss">●</span> rex server: manna still running
            <span className="mt-2 block font-display text-6xl text-ink tabular-nums">{count}</span>
          </p>
          <button type="button" className={btnPrimary} onClick={reopen} disabled={open} tabIndex={open ? -1 : 0} aria-hidden={open}>
            Open Exodus again
          </button>
        </div>
        <div
          inert={!open}
          data-open={open || undefined}
          className="absolute inset-0 origin-bottom translate-y-10 scale-90 opacity-0 transition-[opacity,translate,scale] duration-300 ease-rise data-open:translate-y-0 data-open:scale-100 data-open:opacity-100"
        >
          <Pane
            className="h-full shadow-pop"
            title="manna: gather.sh"
            right={
              <button
                type="button"
                aria-label="Close the window"
                onClick={() => setClosedAt(count)}
                className="grid size-11 place-items-center rounded-md text-xl transition-colors hover:bg-danger hover:text-on-ink"
              >
                ×
              </button>
            }
          >
            <ol className="p-4 leading-7">
              {Array.from({ length: VISIBLE }, (_, i) => count - VISIBLE + 1 + i).map((n) => (
                <li key={n} className="tabular-nums">
                  <span className="text-moss">ok</span> gathered omer #{n}
                  {away && n > away[0] && n <= away[1] && <span className="text-accent"> <span className="max-sm:hidden">while you were gone</span><span className="sm:hidden">missed</span></span>}
                </li>
              ))}
            </ol>
            <p className="border-t border-line px-4 py-3 text-soft">
              {missed > 0 ? `${missed} lines arrived with the window closed` : "press × to close the window"}
            </p>
          </Pane>
        </div>
      </Reveal>
    </section>
  );
}
