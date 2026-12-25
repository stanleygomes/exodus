import { useEffect, useRef } from "react";
import { reducedMotion, useTheme } from "../hooks";

const CELL_W = 10;
const CELL_H = 18;
/** A água é feita do que se digita num terminal. */
const WATER =
  "rex attach work && ssh jerusalem | tail -f app.log ; git rebase -i main > /dev/null ; cargo test --all ; kubectl get pods ; vim main.rs ; htop ; make check ; ";
const FOAM = "{}()|/\\<>;:";

const ease = (x: number) => 1 - (1 - x) ** 3;
const hash = (a: number, b: number) => {
  const s = Math.sin(a * 127.1 + b * 311.7) * 43758.5453;
  return s - Math.floor(s);
};

/** Meia largura da passagem seca naquela linha: abre mais embaixo. */
function gapAt(row: number, rows: number, width: number, open: number, t: number) {
  // No celular a água sai quase toda da tela, para não passar por cima do texto.
  const edge = width < 640 ? width / 2 + 8 : width / 2 - 18;
  const full = Math.min(edge, 430 + 190 * (row / rows));
  const wobble = Math.sin(row * 0.34 + t * 1.4) * 14 + Math.sin(row * 0.13 - t) * 12;
  return ease(open) * (full + wobble);
}

function cell(col: number, row: number, depth: number, t: number): [layer: number, char: string] | null {
  const h = hash(col, row);
  if (depth < 0) return depth > -5 && h < 0.035 ? [1, "."] : null;
  if (depth < 1.6) return [2, FOAM[Math.floor((h * 97 + t * 3) % FOAM.length)]];
  const wave = Math.sin(col * 0.17 + t + row * 0.32) + Math.sin(col * 0.06 - t * 0.7 + row * 0.12) * 0.8;
  if (wave > 0.55) return [1, WATER[(col + row * 37 + Math.floor(t * 2)) % WATER.length]];
  if (wave > -0.5) return [0, h > 0.5 ? "~" : "-"];
  return h > 0.82 ? [0, "."] : null;
}

/** O mar que se abre. Move com a abertura, o scroll e o mouse; depois assenta. */
export function Sea() {
  const ref = useRef<HTMLCanvasElement>(null);
  const kick = useRef<(energy: number) => void>(() => {});
  const { theme } = useTheme();

  useEffect(() => {
    const canvas = ref.current;
    const ctx = canvas?.getContext("2d");
    if (!canvas || !ctx) return;
    const still = reducedMotion();
    let frame = 0;
    let last = 0;
    let t = 4;
    let open = still ? 1 : 0;
    let energy = still ? 0 : 1.6;

    const draw = () => {
      const { clientWidth: w, clientHeight: h } = canvas;
      const css = getComputedStyle(canvas);
      const inks = [
        [css.color, 0.3],
        [css.color, 0.62],
        [css.getPropertyValue("--text"), 0.85],
      ] as const;
      const cols = Math.ceil(w / CELL_W);
      const rows = Math.ceil(h / CELL_H);
      ctx.clearRect(0, 0, w, h);
      ctx.font = '500 15px "IBM Plex Mono", monospace';
      for (let r = 0; r < rows; r++) {
        const gap = gapAt(r, rows, w, open, t);
        inks.forEach(([color, alpha], layer) => {
          ctx.fillStyle = color;
          ctx.globalAlpha = alpha;
          for (let c = 0; c < cols; c++) {
            const depth = (Math.abs(c * CELL_W + CELL_W / 2 - w / 2) - gap) / CELL_W;
            const hit = depth < -5 ? null : cell(c, r, depth, t);
            if (hit && hit[0] === layer && hit[1] !== " ") ctx.fillText(hit[1], c * CELL_W, r * CELL_H + 14);
          }
        });
      }
    };

    const tick = (now: number) => {
      const dt = Math.min(0.05, (now - last) / 1000);
      // 30 quadros por segundo bastam para texto.
      if (dt >= 0.03) {
        last = now;
        t += dt * (0.4 + energy);
        open = Math.min(1, open + dt / 2.2);
        energy *= 1 - dt * 0.7;
        draw();
      }
      frame = open < 1 || energy > 0.04 ? requestAnimationFrame(tick) : 0;
    };

    const push = (amount: number) => {
      if (still) return draw();
      energy = Math.min(1.8, energy + amount);
      if (!frame) {
        last = performance.now();
        frame = requestAnimationFrame(tick);
      }
    };
    kick.current = push;

    const resize = () => {
      const dpr = Math.min(2, devicePixelRatio);
      canvas.width = canvas.clientWidth * dpr;
      canvas.height = canvas.clientHeight * dpr;
      ctx.setTransform(dpr, 0, 0, dpr, 0, 0);
      draw();
      push(0.1);
    };
    const onScroll = () => scrollY < canvas.clientHeight && push(0.12);
    const onMove = () => scrollY < canvas.clientHeight && push(0.04);
    const ro = new ResizeObserver(resize);
    ro.observe(canvas);
    addEventListener("scroll", onScroll, { passive: true });
    addEventListener("pointermove", onMove, { passive: true });
    document.fonts.ready.then(() => push(0.1));
    return () => {
      cancelAnimationFrame(frame);
      ro.disconnect();
      removeEventListener("scroll", onScroll);
      removeEventListener("pointermove", onMove);
    };
  }, []);

  useEffect(() => kick.current(0.2), [theme]);

  return <canvas ref={ref} aria-hidden="true" className="sea-fade absolute inset-0 size-full text-accent" />;
}
