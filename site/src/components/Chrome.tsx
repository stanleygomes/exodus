import { useEffect, useRef, useState } from "react";
import { WINDOWS } from "../data";
import { useTheme } from "../hooks";

export function TopBar() {
  const { theme, toggle } = useTheme();
  const next = theme === "dark" ? "light" : "dark";
  return (
    <header className="absolute inset-x-0 top-0 z-20 flex items-center justify-between px-5 py-4 font-mono text-sm">
      <a href="#sea" className="flex min-h-11 items-center gap-2.5 rounded-md bg-page pr-3 font-medium text-ink">
        <img src="/icon.svg" alt="" width={32} height={32} />
        exodus
      </a>
      <button
        type="button"
        onClick={toggle}
        aria-label={`Switch to ${next} mode`}
        className="min-h-11 rounded-md border border-control bg-card px-4 text-ink transition-colors hover:bg-muted"
      >
        --{next}
      </button>
    </header>
  );
}

/** Seção atual: a última cujo topo já passou do meio da tela. */
function useCurrent(percent: React.RefObject<HTMLSpanElement | null>) {
  const [current, setCurrent] = useState<string>(WINDOWS[0].id);
  useEffect(() => {
    let frame = 0;
    const update = () => {
      frame = 0;
      const passed = WINDOWS.filter(({ id }) => (document.getElementById(id)?.getBoundingClientRect().top ?? Infinity) < innerHeight / 2);
      setCurrent(passed.at(-1)?.id ?? WINDOWS[0].id);
      const max = document.documentElement.scrollHeight - innerHeight;
      const p = max > 0 ? Math.round((scrollY / max) * 100) : 0;
      if (percent.current) percent.current.textContent = p >= 100 ? "(END)" : `${p}%`;
    };
    const onScroll = () => {
      frame ||= requestAnimationFrame(update);
    };
    update();
    addEventListener("scroll", onScroll, { passive: true });
    return () => {
      cancelAnimationFrame(frame);
      removeEventListener("scroll", onScroll);
    };
  }, [percent]);
  return current;
}

/** A navegação é a barra de um multiplexador; os números também são atalhos. */
export function StatusBar() {
  const percent = useRef<HTMLSpanElement>(null);
  const list = useRef<HTMLDivElement>(null);
  const current = useCurrent(percent);

  useEffect(() => {
    const onKey = (e: KeyboardEvent) => {
      if (e.ctrlKey || e.metaKey || e.altKey) return;
      const target = /^\d$/.test(e.key) ? WINDOWS[Number(e.key)] : undefined;
      if (target) document.getElementById(target.id)?.scrollIntoView();
    };
    addEventListener("keydown", onKey);
    return () => removeEventListener("keydown", onKey);
  }, []);

  // No celular a barra rola sozinha até a janela atual.
  useEffect(() => {
    const box = list.current;
    const item = box?.querySelector<HTMLElement>("[aria-current]");
    if (box && item) box.scrollTo({ left: item.offsetLeft - box.clientWidth / 2 + item.clientWidth / 2, behavior: "smooth" });
  }, [current]);

  return (
    <nav aria-label="Sections" className="fixed inset-x-0 bottom-0 z-30 flex items-stretch bg-ink font-mono text-sm text-on-ink">
      <span className="hidden items-center bg-accent px-4 font-medium text-page sm:flex">[exodus]</span>
      <div ref={list} className="relative flex grow overflow-x-auto [scrollbar-width:none]">
        {WINDOWS.map(({ id, name }, i) => (
          <a
            key={id}
            href={`#${id}`}
            aria-current={id === current ? "true" : undefined}
            className="flex min-h-11 items-center px-3 whitespace-nowrap opacity-75 transition-opacity -outline-offset-4 hover:opacity-100 aria-[current]:font-medium aria-[current]:underline aria-[current]:underline-offset-4 aria-[current]:opacity-100"
          >
            {i}:{name}
            <span aria-hidden="true" className="w-[1ch]">
              {id === current ? "*" : ""}
            </span>
          </a>
        ))}
      </div>
      <span className="hidden items-center px-4 opacity-75 lg:flex">press 0-{WINDOWS.length - 1} to jump</span>
      <span ref={percent} aria-hidden="true" className="flex w-16 shrink-0 items-center justify-end pr-4 tabular-nums" />
    </nav>
  );
}
