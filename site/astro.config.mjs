import { defineConfig } from 'astro/config';
import starlight from '@astrojs/starlight';
import { ExpressiveCodeTheme } from '@astrojs/starlight/expressive-code';
import { readFileSync } from 'node:fs';

// Served by GitHub Pages under the joshka.net user site, so every URL carries this prefix.
const base = '/ratatui-diff';
const canonicalBasePathScript = [
  `if (location.pathname === '${base}') {`,
  `  location.replace('${base}/' + location.search + location.hash);`,
  '}',
].join('\n');

const aardvarkInk = ExpressiveCodeTheme.fromJSONString(
  readFileSync(new URL('./src/themes/aardvark-ink.json', import.meta.url), 'utf8'),
);

export default defineConfig({
  site: 'https://www.joshka.net',
  base,
  trailingSlash: 'always',
  integrations: [
    starlight({
      title: 'ratatui-diff',
      description: 'A diff widget for Ratatui, with unified, inline, and split views.',
      customCss: [
        '@fontsource/fira-sans/latin-400.css',
        '@fontsource/fira-sans/latin-400-italic.css',
        '@fontsource/fira-sans/latin-600.css',
        '@fontsource-variable/fira-code/index.css',
        './src/styles/custom.css',
      ],
      expressiveCode: {
        themes: [aardvarkInk, 'starlight-light'],
        defaultProps: { overridesByLang: { 'sh,bash,console': { frame: 'none' } } },
        styleOverrides: {
          borderRadius: '0.5rem',
          borderColor: 'var(--panel-border)',
          codeBackground: 'var(--sl-color-gray-6)',
          frames: {
            editorTabBarBackground: 'var(--panel)',
            editorTabBarBorderBottomColor: 'var(--panel-border)',
            editorActiveTabBackground: 'var(--sl-color-gray-6)',
            editorActiveTabIndicatorTopColor: 'transparent',
            editorActiveTabIndicatorBottomColor: 'transparent',
            terminalBackground: 'var(--sl-color-gray-6)',
            terminalTitlebarBackground: 'var(--panel)',
            terminalTitlebarBorderBottomColor: 'var(--panel-border)',
            frameBoxShadowCssValue: 'none',
          },
        },
      },
      head: [
        {
          tag: 'script',
          content: canonicalBasePathScript,
        },
      ],
      editLink: {
        baseUrl: 'https://github.com/joshka/ratatui-diff/edit/main/site/',
      },
      social: [
        {
          icon: 'github',
          label: 'GitHub',
          href: 'https://github.com/joshka/ratatui-diff',
        },
      ],
      sidebar: [
        {
          label: 'Start',
          items: [
            { label: 'Overview', link: '/' },
            { label: 'Getting started', slug: 'getting-started' },
            { label: 'Choose an input', slug: 'guides/inputs' },
          ],
        },
        {
          label: 'Guides',
          items: [
            { label: 'Appearance', slug: 'guides/appearance' },
            { label: 'Syntax colors', slug: 'guides/syntax' },
            { label: 'Navigation and search', slug: 'guides/navigation' },
            { label: 'Selection and hit-testing', slug: 'guides/selection' },
            { label: 'Folding and file headers', slug: 'guides/folding' },
          ],
        },
        {
          label: 'Reference',
          items: [
            { label: 'Interactive viewer', slug: 'reference/viewer' },
            { label: 'Performance', slug: 'reference/performance' },
            { label: 'API reference (docs.rs)', link: 'https://docs.rs/ratatui-diff' },
            { label: 'Changelog', link: 'https://github.com/joshka/ratatui-diff/blob/main/CHANGELOG.md' },
          ],
        },
      ],
    }),
  ],
});
