import { Prompt, Reveal, Title, Wipe } from "./ui";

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
    </section>
  );
}
