import { useEffect, useRef } from "react";
import { INSTALL, REPO } from "../data";
import { useCopy } from "../hooks";
import { Sea } from "./Sea";
import { btnPrimary, btnSecondary, Cursor, Shot } from "./ui";

/** A janela deita no começo e fica em pé conforme a página rola. */
function useTilt() {
  const ref = useRef<HTMLDivElement>(null);
  useEffect(() => {
    let frame = 0;
    const update = () => {
      frame = 0;
      ref.current?.style.setProperty("--tilt", String(Math.max(0, 1 - scrollY / 420)));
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
  }, []);
  return ref;
}

export function Hero() {
  const tilt = useTilt();
  const { state, copy } = useCopy();
  return (
    <section id="sea" className="relative overflow-hidden px-5 pt-28 pb-20 sm:pt-32">
      <Sea />
      <div className="relative mx-auto max-w-3xl text-center">
        <h1 className="animate-rise font-display text-5xl leading-[0.98] font-medium tracking-tight text-balance text-ink [animation-delay:900ms] sm:text-8xl">
          Let my terminals go
          <Cursor />
        </h1>
        <p className="mx-auto mt-7 max-w-xl animate-rise text-lg leading-relaxed text-pretty [animation-delay:1100ms]">
          Rex keeps your terminals alive, but its apps live on the Mac and iPhone. Exodus is the way out: the same live sessions, in a native
          Linux window.
        </p>
        <div className="mt-8 flex animate-rise flex-col justify-center gap-3 [animation-delay:1300ms] sm:flex-row">
          <a className={btnSecondary} href={REPO}>
            Read the source
          </a>
          <button type="button" className={btnPrimary} onClick={() => copy(INSTALL)}>
            <span aria-live="polite">
              {state === "copied" ? "Copied. Paste it in a terminal" : state === "failed" ? "Copy failed, see Install below" : "Copy the install command"}
            </span>
          </button>
        </div>
      </div>
      <div className="relative mx-auto mt-14 max-w-6xl animate-rise [animation-delay:1500ms]">
        <div ref={tilt} className="tilt">
          <Shot
            name="scene"
            eager
            alt="Exodus with sessions in the sidebar, Claude Code working in one pane and a passing test run in the other"
          />
        </div>
      </div>
    </section>
  );
}
