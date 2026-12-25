import { type RefObject, useCallback, useEffect, useState, useSyncExternalStore } from "react";

export const reducedMotion = () => matchMedia("(prefers-reduced-motion: reduce)").matches;

/** Está na tela? Com `once`, fica verdadeiro depois da primeira vez. */
export function useInView(ref: RefObject<Element | null>, once = true, margin = "-15% 0px") {
  const [seen, setSeen] = useState(false);
  useEffect(() => {
    const el = ref.current;
    if (!el) return;
    const io = new IntersectionObserver(
      ([entry]) => {
        setSeen(entry.isIntersecting);
        if (entry.isIntersecting && once) io.disconnect();
      },
      { rootMargin: margin },
    );
    io.observe(el);
    return () => io.disconnect();
  }, [ref, once, margin]);
  return seen;
}

const themeListeners = new Set<() => void>();
const readTheme = () => (document.documentElement.dataset.theme === "dark" ? "dark" : "light");

export function useTheme() {
  const theme = useSyncExternalStore((cb) => {
    themeListeners.add(cb);
    return () => themeListeners.delete(cb);
  }, readTheme);
  const toggle = useCallback(() => {
    const next = readTheme() === "dark" ? "light" : "dark";
    const apply = () => {
      document.documentElement.dataset.theme = next;
      themeListeners.forEach((cb) => cb());
    };
    try {
      localStorage.setItem("theme", next);
    } catch {
      // Sem armazenamento: vale só nesta visita.
    }
    if (document.startViewTransition && !reducedMotion()) document.startViewTransition(apply);
    else apply();
  }, []);
  return { theme, toggle };
}

/** Copia e diz por 2 s o que aconteceu. */
export function useCopy() {
  const [state, setState] = useState<"idle" | "copied" | "failed">("idle");
  useEffect(() => {
    if (state === "idle") return;
    const id = setTimeout(() => setState("idle"), 2000);
    return () => clearTimeout(id);
  }, [state]);
  const copy = (text: string) =>
    navigator.clipboard.writeText(text).then(
      () => setState("copied"),
      () => setState("failed"),
    );
  return { state, copy };
}
