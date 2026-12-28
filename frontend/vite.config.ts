import { fileURLToPath } from 'node:url';
import tailwindcss from '@tailwindcss/vite';
import vue from '@vitejs/plugin-vue';
import { defineConfig } from 'vite';

const api = process.env.API_URL ?? 'http://127.0.0.1:8000';

export default defineConfig({
    plugins: [vue(), tailwindcss()],
    resolve: { alias: { '@': fileURLToPath(new URL('./src', import.meta.url)) } },
    server: {
        // The API must share this origin: sessions are same-origin cookies (ADR-001). Keeping the
        // Host header makes emailed links open this server...
        proxy: { '/api': { target: api, changeOrigin: false } },
    },
});
