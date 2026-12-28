import { createPinia } from 'pinia';
import { createApp } from 'vue';
import App from './App.vue';
import { whenSignedOut } from './lib/api';
import { router } from './router';
import { useSession } from './stores/session';
import './styles/app.css';

const app = createApp(App).use(createPinia()).use(router);
const session = useSession();

whenSignedOut(() => {
    if (session.me) {
        session.me = null;
        void router.push({ path: '/sign-in', query: { next: router.currentRoute.value.fullPath } });
    }
});

app.mount('#app');
