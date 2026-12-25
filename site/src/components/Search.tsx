import { EXTRAS } from "../data";
import { Prompt, Reveal, Title, Wipe } from "./ui";

export function Search() {
  return (
    <section id="search" className="border-t border-line bg-card py-24 lg:py-32">
      <div className="mx-auto max-w-6xl px-5">
        <div className="grid gap-12 lg:grid-cols-[5fr_7fr] lg:items-center lg:gap-16">
          <Reveal>
            <Prompt cmd="grep -r ark ." />
            <Title>Seek and you will find</Title>
            <p className="mt-6 max-w-md text-lg leading-relaxed">
              Press{" "}
              <kbd className="rounded border border-control bg-balloon px-1.5 py-0.5 font-mono text-sm whitespace-nowrap text-ink">Ctrl+K</kbd> and type
              a few letters. One search covers every tab, session and note, on every machine you are connected to.
            </p>
          </Reveal>
          <Wipe name="search" focus={null} alt="Typing ar in the search lists the session noah's ark, two of its tabs and a note called Ark checklist" />
        </div>

        <Reveal className="mt-24">
          <h3 className="font-display text-3xl font-medium text-ink">Also on board</h3>
          <dl className="mt-8 grid gap-x-12 gap-y-8 sm:grid-cols-2 lg:grid-cols-3">
            {EXTRAS.map(([name, text]) => (
              <div key={name} className="border-t border-line pt-4">
                <dt className="font-mono font-medium text-ink">{name}</dt>
                <dd className="mt-2 leading-relaxed">{text}</dd>
              </div>
            ))}
          </dl>
        </Reveal>
      </div>
    </section>
  );
}
