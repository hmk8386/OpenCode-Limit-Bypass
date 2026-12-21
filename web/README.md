# opc-bypass website

Standalone landing page for the opc-bypass project. Built with Vite, React, and TypeScript. All site code and dependencies live in this directory.

## Development

```powershell
npm install
npm run dev
```

## Production build

```powershell
npm run build
npm run preview
```

The production output is written to `dist/`.

## Structure

- `src/sections/` contains the page sections.
- `src/components/` contains shared UI: header, footer, copy button, code block, and the prefix illustration.
- `src/styles.css` contains the full design system and responsive layout.
- `public/` contains the favicon and social sharing image.

The page is static after build and can be deployed to any static host.
