import { useRef } from "react";
import { MAN } from "../data";
import { useInView } from "../hooks";
import { Prompt, Reveal, Shot, Title } from "./ui";

function Wipe({ name, alt, focus }: { name: string; alt: string; focus: string }) {
  const ref = useRef<HTMLDivElement>(null);
  const seen = useInView(ref);
  return (
    <div ref={ref} className="min-h-40">
      <div className={seen ? "animate-wipe" : "opacity-0"}>
        <Shot name={name} alt={alt} focus={focus} />
      </div>
    </div>
  );
}

export function Git() {
  return (
    <section id="git" className="mx-auto max-w-6xl px-5 py-24 lg:py-32">
      <div className="grid gap-8 lg:grid-cols-2 lg:items-end">
        <Reveal>
          <Prompt cmd="git diff" />
          <Title>Read it before you ship it</Title>
        </Reveal>
        <Reveal>
          <p className="max-w-md text-lg leading-relaxed">
            The Git panel follows the tab you are in. Stage a file, a hunk or a few lines, write the commit, browse history and stashes, all beside the
            terminal that made the change.
          </p>
        </Reveal>
      </div>
      <div className="mt-12">
        <Wipe focus="object-right" name="git" alt="A terminal, the Git panel with two changes and the diff of main.rs side by side" />
      </div>

      <div className="mt-28 grid gap-12 lg:grid-cols-[3fr_2fr]">
        <div className="self-start lg:sticky lg:top-24">
          <Wipe focus="object-center" name="search" alt="Global search listing a session, two tabs and a note that match the letters ar" />
        </div>
        <Reveal className="font-mono text-[15px]">
          <p className="flex justify-between text-soft">
            <span>EXODUS(1)</span>
            <span>EXODUS(1)</span>
          </p>
          <h3 className="mt-6 font-medium text-ink">NAME</h3>
          <p className="mt-1 pl-6">exodus: Rex terminals on the Linux desktop</p>
          <h3 className="mt-6 font-medium text-ink">ALSO IN THE BOX</h3>
          <dl className="pl-6">
            {MAN.map(([flag, text]) => (
              <div key={flag} className="mt-4">
                <dt className="font-medium text-accent">{flag}</dt>
                <dd className="pl-6 font-sans leading-relaxed">{text}</dd>
              </div>
            ))}
          </dl>
        </Reveal>
      </div>
    </section>
  );
}
