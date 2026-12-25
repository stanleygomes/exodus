import { useState } from "react";
import { slug, THEMES } from "../data";
import { Prompt, Title } from "./ui";

/** A seção inteira veste o tema escolhido, com a tela de temas do app nele. */
export function Themes() {
  const [[theme, before], setTheme] = useState<[string, string]>(["Monokai", "Monokai"]);
  const id = slug(theme);
  const pick = (next: string) => next !== theme && setTheme([next, theme]);

  return (
    <section id="themes" data-paint={slug(before)} className="relative overflow-hidden bg-paint">
      <div key={id} data-paint={id} className={`bg-paint text-paint-dim ${theme === before ? "" : "animate-flood"}`}>
        <div className="mx-auto grid max-w-6xl gap-12 px-5 py-24 lg:grid-cols-[5fr_7fr] lg:items-center lg:gap-16 lg:py-32">
          <div>
            <Prompt cmd="exodus theme list" className="text-paint-accent" />
            <Title className="text-paint-fg">A coat of many colors</Title>
            <p className="mt-6 max-w-md text-lg leading-relaxed">Pick a theme and the whole window changes. So does this page.</p>
            <div className="mt-8 grid max-w-md grid-cols-2 gap-x-6 font-mono text-sm">
              {Object.entries(THEMES).map(([mode, names]) => (
                <div key={mode} role="group" aria-label={`${mode} themes`}>
                  <p className="mb-1 opacity-80">{mode}</p>
                  {names.map((name) => (
                    <button
                      key={name}
                      type="button"
                      aria-pressed={name === theme}
                      autoFocus={name === theme && theme !== before}
                      onClick={() => pick(name)}
                      className="group flex min-h-11 w-full items-center text-left whitespace-nowrap transition-colors hover:text-paint-fg focus-visible:outline-paint-accent aria-pressed:font-medium aria-pressed:text-paint-fg lg:min-h-9"
                    >
                      <span aria-hidden="true" className="w-[2ch] text-paint-accent opacity-0 group-aria-pressed:opacity-100">
                        *
                      </span>
                      {name}
                    </button>
                  ))}
                </div>
              ))}
            </div>
            <p className="mt-6 max-w-md text-[15px] leading-relaxed">
              Ghostty themes work too. Drop yours in <code className="font-mono text-sm text-paint-fg">~/.config/exodus/themes</code>
            </p>
          </div>
          <img
            src={`/shots/settings-${id}.webp`}
            width={1432}
            height={1118}
            loading="lazy"
            alt={`The appearance settings of Exodus with ${theme} selected`}
            className="aspect-[1432/1118] w-full rounded-lg border border-paint-dim/40 shadow-window"
          />
        </div>
      </div>
    </section>
  );
}
