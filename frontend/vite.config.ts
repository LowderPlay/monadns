import { fileURLToPath } from "node:url";
import { svelte } from "@sveltejs/vite-plugin-svelte";
import tailwindcss from "@tailwindcss/vite";
import { defineConfig, loadEnv } from "vite";

// https://vite.dev/config/
export default defineConfig(({ mode }) => {
	// Load env file based on `mode` in the current working directory.
	// Set the third parameter to '' to load all env regardless of the
	// `VITE_` prefix.
	const env = loadEnv(mode, process.cwd(), "");
	return {
		plugins: [svelte(), tailwindcss()],
		resolve: { alias: { "$lib": fileURLToPath(new URL("./src/lib", import.meta.url)) } },
		server: {
			proxy: {
				"/api": env.DEVELOPMENT_API_HOST,
				"/swagger": env.DEVELOPMENT_API_HOST,
			},
		},
	};
});
