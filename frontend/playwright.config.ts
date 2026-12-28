import { defineConfig } from '@playwright/test';

/**
 * Set to test a running copy, such as staging, instead of starting one. Its database must hold nothing but the fresh
 * demo data.
 */
const target = process.env.E2E_URL;

export default defineConfig({
    testDir: './e2e',
    // The tests share one database, so none may rely on another's records...
    fullyParallel: true,
    workers: 4,
    // GitHub's machines take three times as long as a desk...
    timeout: process.env.CI ? 90_000 : 20_000,
    expect: { timeout: process.env.CI ? 15_000 : 5000 },
    // Only the server that we start talks to the stand-in for the AI provider...
    testIgnore: target ? '**/assistant.spec.ts' : undefined,
    forbidOnly: !!process.env.CI,
    reporter: 'list',
    use: {
        baseURL: target ?? 'http://127.0.0.1:5183',
        ignoreHTTPSErrors: !!target,
        channel: 'chrome',
        contextOptions: { reducedMotion: 'reduce' },
        trace: 'retain-on-failure',
    },
    webServer: target ? [] : [
        { command: 'node e2e/provider.mjs', url: 'http://127.0.0.1:5184' },
        {
            command: './e2e/server.sh',
            url: 'http://127.0.0.1:8110/up',
            timeout: 600_000,
            gracefulShutdown: { signal: 'SIGTERM', timeout: 5000 },
        },
        {
            // The built app in its own folder, so it can run next to someone's `npm run dev`...
            command:
                'npx vite build --outDir node_modules/.e2e --emptyOutDir --logLevel warn && npx vite preview --outDir node_modules/.e2e --host 127.0.0.1 --port 5183 --strictPort',
            url: 'http://127.0.0.1:5183',
            env: { API_URL: 'http://127.0.0.1:8110' },
        },
    ],
});
