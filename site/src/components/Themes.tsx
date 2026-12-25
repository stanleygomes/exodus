import { useState } from "react";
import { slug, THEMES } from "../data";
import { Prompt, Title } from "./ui";

/** A seção inteira veste o tema escolhido, com os prints daquele tema. */
export function Themes() {
  const [[theme, before], setTheme] = useState<[string, string]>(["Monokai", "Monokai"]);
  const id = slug(theme);
  const pick = (next: string) => next !== theme && setTheme([next, theme]);

  return (
    <section id="themes" data-paint={slug(before)} className="relative overflow-hidden bg-paint">
      <div key={id} data-paint={id} className={`bg-paint text-paint-dim ${theme === before ? "" : "animate-flood"}`}>
        <div className="mx-auto max-w-6xl px-5 py-24 lg:py-32">
          <Prompt key={id} cmd={`exodus theme set "${theme}" --show`} className="text-paint-accent" />
          <div className="grid gap-8 lg:grid-cols-[1fr_1fr] lg:items-end">
            <Title className="text-paint-fg">A coat of many colors</Title>
            <p className="max-w-md text-lg leading-relaxed">
              Nine themes come built in. The sidebar, the panels and the terminal all change together. Pick one and this page wears it.
            </p>
          </div>
          <div role="group" aria-label="Theme" className="mt-10 flex flex-wrap gap-2">
            {THEMES.map((name) => (
              <button
                key={name}
                type="button"
                data-paint={slug(name)}
                aria-pressed={name === theme}
                autoFocus={name === theme && theme !== before}
                onClick={() => pick(name)}
                className="flex min-h-11 items-center gap-2.5 rounded-md border border-paint-dim/50 bg-paint px-4 font-mono text-sm text-paint-fg transition-colors hover:border-paint-accent focus-visible:outline-paint-accent aria-pressed:border-paint-accent aria-pressed:ring-2 aria-pressed:ring-paint-accent"
              >
                <span className="size-2.5 rounded-full bg-paint-accent" />
                {name}
              </button>
            ))}
          </div>
          <p className="mt-6 leading-relaxed">
            <strong className="font-semibold text-paint-fg">Compatible with Ghostty themes.</strong> Bring your own: drop the file in{" "}
            <code className="font-mono text-sm break-words text-paint-fg">~/.config/exodus/themes</code> and it shows up, no restart.
          </p>
          <div className="relative mt-12 pb-10 sm:pb-24 lg:pb-32">
            <img
              src={`/shots/scene-${id}.webp`}
              width={2000}
              height={1250}
              loading="lazy"
              alt={`Exodus using the ${theme} theme`}
              className="w-full rounded-lg border border-paint-dim/30 shadow-window lg:w-[88%]"
            />
            <img
              src={`/shots/settings-${id}.webp`}
              width={1432}
              height={1118}
              loading="lazy"
              alt={`The appearance settings with ${theme} selected`}
              className="mt-4 w-full rounded-lg border border-paint-dim/40 shadow-window sm:absolute sm:right-0 sm:bottom-0 sm:mt-0 sm:w-[56%]"
            />
          </div>
        </div>
      </div>
    </section>
  );
}
