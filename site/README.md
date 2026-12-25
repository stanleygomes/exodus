# Site do Exodus

Página de apresentação (React + Tailwind 4 + Vite), no visual noemi-ui. Só
`react` e `react-dom` vão para o navegador; animação é CSS, canvas e
`IntersectionObserver`.

```sh
npm install
npm run dev      # http://localhost:5173
npm run build    # confere os tipos e gera dist/
```

- `src/data.ts`: textos dos comandos, temas e links.
- `public/shots/`: prints reais do app (v1.5.0) num Rex isolado, com dados de
  demonstração. `scene-*` e `settings-*` têm um por tema; os outros, um claro
  e um escuro.
- As paletas em `src/index.css` copiam as de
  `crates/exodus-app/src/settings/themes/`.

Na Vercel: Root Directory `site`, preset Vite. Ainda não está publicado.
