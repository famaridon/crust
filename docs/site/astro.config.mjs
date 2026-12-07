// @ts-check
import { defineConfig } from 'astro/config';
import starlight from '@astrojs/starlight';

// Internal links in Markdown are written absolute, with this base (Starlight does not
// prefix them): "/crust/guides/x/". scripts/sync-docs.mjs does it for synced pages.
const base = '/crust';

// Published on GitHub Pages as a project site: https://famaridon.github.io/crust/
export default defineConfig({
	site: 'https://famaridon.github.io',
	base,
	integrations: [
		starlight({
			title: 'crust',
			description:
				'100% local MQTT bridge for the Rosières RFZ7970IN-E connected oven (Candy simply-Fi), with Home Assistant discovery.',
			logo: { src: './src/assets/logo.svg', alt: 'crust' },
			favicon: '/favicon.svg',
			customCss: ['./src/styles/theme.css'],
			social: [{ icon: 'github', label: 'GitHub', href: 'https://github.com/famaridon/crust' }],
			editLink: { baseUrl: 'https://github.com/famaridon/crust/edit/main/docs/site/' },
			sidebar: [
				{
					label: 'Guides',
					items: [
						{ label: 'Getting started', slug: 'guides/getting-started' },
						{ label: 'Configuration', slug: 'guides/configuration' },
						{ label: 'Deploy', items: [{ autogenerate: { directory: 'guides/deploy' } }] },
						{ label: 'Home Assistant & MQTT', slug: 'guides/home-assistant' },
					],
				},
				{
					label: 'Oven models',
					items: [{ autogenerate: { directory: 'models' } }],
				},
				{
					label: 'Protocol',
					items: [{ autogenerate: { directory: 'protocol' } }],
				},
				{ label: 'Architecture', slug: 'architecture' },
				{ label: 'Sources & credits', slug: 'credits' },
			],
		}),
	],
});
