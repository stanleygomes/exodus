import { type ReactNode, useEffect, useRef, useState } from "react";
import { reducedMotion, useInView } from "../hooks";

/** Sobe e aparece quando entra na tela. */
export function Reveal({ children, className = "" }: { children: ReactNode; className?: string }) {
  const ref = useRef<HTMLDivElement>(null);
  const seen = useInView(ref);
  return (
    <div
      ref={ref}
      data-in={seen || undefined}
      className={`translate-y-6 opacity-0 transition-[opacity,translate] duration-700 ease-rise data-in:translate-y-0 data-in:opacity-100 ${className}`}
    >
      {children}
    </div>
  );
}

/** Bloco do cursor; pisca algumas vezes e para. */
export const Cursor = ({ className = "bg-accent" }: { className?: string }) => (
  <span aria-hidden="true" className={`ml-[0.08em] inline-block h-[1em] w-[0.55em] translate-y-[0.14em] animate-blink ${className}`} />
);

/** Comando que se digita quando a seção entra na tela. */
export function Prompt({ cmd, className = "text-soft" }: { cmd: string; className?: string }) {
  const ref = useRef<HTMLParagraphElement>(null);
  const seen = useInView(ref);
  const [n, setN] = useState(0);
  useEffect(() => {
    if (!seen) return;
    if (reducedMotion()) {
      setN(cmd.length);
      return;
    }
    const id = setInterval(() => setN((v) => (v >= cmd.length ? (clearInterval(id), v) : v + 1)), 45);
    return () => clearInterval(id);
  }, [seen, cmd]);
  return (
    <p ref={ref} className={`mb-5 font-mono text-sm sm:text-base ${className}`}>
      <span className="sr-only">{cmd}</span>
      <span aria-hidden="true">
        <span className="opacity-70">~/exodus</span> <span className="font-medium">❯</span> {cmd.slice(0, n)}
        <Cursor className="bg-current" />
      </span>
    </p>
  );
}

export const Title = ({ children, className = "text-ink" }: { children: ReactNode; className?: string }) => (
  <h2 className={`font-display text-4xl leading-[1.05] font-medium tracking-tight text-balance sm:text-6xl ${className}`}>{children}</h2>
);

type ShotProps = { name: string; alt: string; focus?: string | null };

/** Print real do app; o par claro/escuro segue o tema da página. No celular
 *  vira recorte em `focus` para dar leitura (`null`: aparece inteiro). */
export function Shot({ name, alt, eager = false, focus = "object-left" }: ShotProps & { eager?: boolean }) {
  const [light, dark] = name === "scene" ? ["scene-exodus-light", "scene-exodus-dark"] : [`${name}-light`, `${name}-dark`];
  const common = `w-full rounded-lg border border-line object-cover shadow-window ${focus ? `aspect-[4/5] sm:aspect-[8/5] ${focus}` : "aspect-[8/5]"}`;
  const props = { alt, width: 2000, height: 1250, loading: eager ? undefined : ("lazy" as const) };
  return (
    <>
      <img {...props} src={`/shots/${light}.webp`} className={`${common} dark:hidden`} />
      <img {...props} src={`/shots/${dark}.webp`} className={`${common} hidden dark:block`} />
    </>
  );
}

/** Print que se revela da esquerda para a direita ao entrar na tela. */
export function Wipe(props: ShotProps) {
  const ref = useRef<HTMLDivElement>(null);
  const seen = useInView(ref);
  return (
    <div ref={ref} className={seen ? "animate-wipe" : "opacity-0"}>
      <Shot {...props} />
    </div>
  );
}

/** Moldura de terminal feita em HTML. */
export function Pane({ title, right, children, className = "" }: { title: ReactNode; right?: ReactNode; children: ReactNode; className?: string }) {
  return (
    <div className={`overflow-hidden rounded-lg border border-line bg-card font-mono text-sm ${className}`}>
      <div className="flex min-h-12 items-center justify-between gap-3 border-b border-line pr-1 pl-4 text-soft">
        <span className="flex min-w-0 items-center gap-2 truncate">{title}</span>
        {right}
      </div>
      {children}
    </div>
  );
}

export const btn =
  "inline-flex min-h-12 items-center justify-center gap-2 rounded-md border px-5 text-[15px] font-semibold whitespace-nowrap transition-colors duration-150";
export const btnPrimary = `${btn} border-ink bg-ink text-on-ink hover:bg-ink-hover`;
export const btnSecondary = `${btn} border-control bg-card text-ink hover:bg-muted`;
