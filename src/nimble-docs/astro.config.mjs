// @ts-check
import { defineConfig } from 'astro/config';
import starlight from '@astrojs/starlight';

// Served from GitHub Pages at https://kerwincarpede.github.io/nimble/, so
// every link inside the site starts with the /nimble base.
export default defineConfig({
	site: 'https://kerwincarpede.github.io',
	base: '/nimble',
	integrations: [
		starlight({
			title: 'Nimble',
			description:
				'Open the apps, folders and websites a project needs, put every window where it belongs, and reach it all from one key. For Windows, macOS and Linux.',
			logo: { src: './src/assets/logo.svg' },
			favicon: '/favicon.svg',
			social: [{ icon: 'github', label: 'GitHub', href: 'https://github.com/kerwincarpede/nimble' }],
			editLink: {
				baseUrl: 'https://github.com/kerwincarpede/nimble/edit/main/src/nimble-docs/',
			},
			sidebar: ['install'],
		}),
	],
});
