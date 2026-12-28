# Vue 3 frontend

```shell
npm ci
npm run dev        # http://localhost:5173, with the API running on port 8000
npm run build      # type check, then dist/
npm run test:e2e   # real API and Chrome, own database
```

- `src/pages/` one file per route, `src/layouts/` the signed-in shell and the guest card, `src/stores/session.ts` the user, tenant, branch and permissions.
- `src/lib/api.ts` is the only place that calls the API: CSRF token, error shape, ended sessions. `useRequest` tracks busy and error state.
- `src/components/ui/` comes from shadcn-vue: `npx shadcn-vue@latest add <name>`.
- Hiding a button is a convenience. The API checks every permission again.
- Show a module in the menu only once it works.
