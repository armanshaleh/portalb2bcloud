import adapter from '@sveltejs/adapter-static';
import { vitePreprocess } from '@sveltejs/vite-plugin-svelte';

/** Built as static files and served by the Rust server under /app (one app, one domain, one sign-in cookie). */
export default {
	preprocess: vitePreprocess(),
	kit: {
		adapter: adapter({ pages: 'build', assets: 'build', fallback: 'index.html', strict: false }),
		paths: { base: '/app' },
		// The Rust server sends the Content-Security-Policy (with hashes of the inline bootstrap script).
		output: { bundleStrategy: 'split' }
	}
};
