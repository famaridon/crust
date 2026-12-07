# crust documentation site

Astro + [Starlight](https://starlight.astro.build) site published to GitHub
Pages at <https://famaridon.github.io/crust/> by
`.github/workflows/docs.yml`.

```sh
npm ci
npm run dev      # http://localhost:4321/crust/
npm run build    # -> dist/
```

`npm run dev` / `npm run build` first run `scripts/sync-docs.mjs`, which copies
the canonical Markdown (`docs/protocol.md`, `docs/REVERSE-ENGINEERING.md`,
`docs/INSTALL-ALPINE-RPI.md`, `docs/models/*.md`, `ARCHITECTURE.md`) and
`docs/icons/` into the site (list in `scripts/sync-docs.mjs`).
Those generated pages are git-ignored: edit the originals, not the copies.
Hand-written pages live in `src/content/docs/index.mdx` and
`src/content/docs/guides/`.
