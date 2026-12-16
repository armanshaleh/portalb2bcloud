import { sveltekit } from '@sveltejs/kit/vite';
import tailwindcss from '@tailwindcss/vite';
import { defineConfig } from 'vite';

export default defineConfig({
	plugins: [tailwindcss(), sveltekit()],
	// `npm run dev` talks to a local Rust server; same-origin cookies and CSRF checks keep working through the proxy.
	server: {
		proxy: {
			'/api': { target: 'http://127.0.0.1:3900', changeOrigin: false },
			'/backend': { target: 'http://127.0.0.1:3900', changeOrigin: false },
			'/static': { target: 'http://127.0.0.1:3900', changeOrigin: false },
			'/auth': { target: 'http://127.0.0.1:3900', changeOrigin: false }
		}
	}
});
