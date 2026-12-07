// Copies the canonical Markdown docs of the repo into the Starlight content
// collection so they stay the single source of truth (edit them in docs/ and
// ARCHITECTURE.md, never the generated copies: see .gitignore).
import { cp, mkdir, readFile, rm, writeFile } from 'node:fs/promises';
import { dirname, join } from 'node:path';
import { fileURLToPath } from 'node:url';

const site = join(dirname(fileURLToPath(import.meta.url)), '..');
const repo = join(site, '..', '..');
const GITHUB = 'https://github.com/famaridon/crust/blob/main';

// `page` is the site path (also the output file under src/content/docs/).
const entries = [
	// Protocol: the specification, then the story of how it was traced (method, then evidence).
	{ src: 'docs/protocol.md', page: 'protocol/index', title: 'simply-Fi protocol', label: 'Specification', order: 0 },
	{ src: 'docs/REVERSE-ENGINEERING.md', page: 'protocol/reverse-engineering', title: 'Reverse engineering', order: 1 },
	{ src: 'docs/VALIDATION-LOG.md', page: 'protocol/validation-log', title: 'Validation log', order: 2 },
	{ src: 'ARCHITECTURE.md', page: 'architecture', title: 'Architecture', order: 0 },
	{ src: 'docs/INSTALL-ALPINE-RPI.md', page: 'guides/deploy/raspberry-pi', title: 'Raspberry Pi (Alpine)', order: 2 },
	{ src: 'docs/models/README.md', page: 'models/index', title: 'Oven models', label: 'Overview', order: 0 },
	{ src: 'docs/models/RFZ7970IN-E.md', page: 'models/rfz7970in-e', title: 'Rosières RFZ7970IN-E', label: 'RFZ7970IN-E', order: 1 },
];

// Maps repo-relative Markdown targets to their page on the site.
const linkMap = new Map(entries.map((e) => [e.src, `/${e.page.replace(/(^|\/)index$/, '')}/`.replace('//', '/')]));

// Internal links are emitted absolute with the site base (keep in sync with
// `base` in astro.config.mjs): relative links break when the URL has no trailing slash.
const BASE = '/crust';
function rewriteLinks(body, srcPath) {
	return body
		.replace(/src="([^"]*icons\/[^"]+)"/g, (_m, src) => {
			const resolved = join(dirname(srcPath), src).replace(/\\/g, '/');
			return `src="${BASE}/${resolved.replace(/^docs\//, '')}"`;
		})
		.replace(/\]\((?!https?:|#|mailto:)([^)\s]+)\)/g, (_m, target) => {
		const [path, hash = ''] = target.split('#');
		const resolved = join(dirname(srcPath), path).replace(/\\/g, '/');
		const page = linkMap.get(resolved);
		if (page) return `](${BASE}${page}${hash ? `#${hash}` : ''})`;
		return `](${GITHUB}/${resolved}${hash ? `#${hash}` : ''})`;
	});
}

async function sync(entry) {
	const raw = await readFile(join(repo, entry.src), 'utf8');
	const match = raw.match(/^#\s+(.+)\r?\n/);
	// The short title goes in the sidebar and page header; the original H1 becomes the description.
	const heading = match ? match[1].trim() : entry.title;
	const body = match ? raw.slice(match[0].length) : raw;
	const front = [
		'---',
		`title: ${JSON.stringify(entry.title)}`,
		`description: ${JSON.stringify(heading)}`,
		'editUrl: ' + JSON.stringify(`https://github.com/famaridon/crust/edit/main/${entry.src}`),
		`sidebar: { order: ${entry.order}${entry.label ? `, label: ${JSON.stringify(entry.label)}` : ''} }`,
		'---',
		`<!-- Generated from ${entry.src} by scripts/sync-docs.mjs — do not edit here. -->`,
		'',
	].join('\n');
	const file = join(site, 'src', 'content', 'docs', `${entry.page}.md`);
	await mkdir(dirname(file), { recursive: true });
	await writeFile(file, front + (heading !== entry.title ? `*${heading}*\n\n` : '') + rewriteLinks(body, entry.src));
}

await rm(join(site, 'src', 'content', 'docs', 'protocol'), { recursive: true, force: true });
await rm(join(site, 'src', 'content', 'docs', 'architecture.md'), { force: true });
await rm(join(site, 'src', 'content', 'docs', 'guides', 'deploy', 'raspberry-pi.md'), { force: true });
await rm(join(site, 'src', 'content', 'docs', 'models'), { recursive: true, force: true });
for (const e of entries) await sync(e);
await cp(join(repo, 'docs', 'icons'), join(site, 'public', 'icons'), { recursive: true });
// Served at https://famaridon.github.io/crust/install.sh for `wget -qO- … | sh`.
await cp(join(repo, 'deploy', 'alpine', 'install.sh'), join(site, 'public', 'install.sh'));
console.log(`synced ${entries.length} docs`);
