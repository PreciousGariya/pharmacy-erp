import { defineStore } from 'pinia';
import { computed, ref } from 'vue';
import { ApiError, api } from '@/lib/api';
import type { Me } from '@/lib/types';

export const useSession = defineStore('session', () => {
    const me = ref<Me | null>(null);
    const loaded = ref(false);

    const context = computed(() => me.value?.context ?? null);
    const branch = computed(() => context.value?.branches.find((item) => item.id === context.value?.branch_id));

    async function load() {
        try {
            me.value = await api<Me>('GET', '/me');
        } catch (error) {
            if (!(error instanceof ApiError && error.status === 401)) {
                throw error;
            }
            me.value = null;
        }
        loaded.value = true;
    }

    /** Returns whether a code is still needed to finish signing in. */
    async function signIn(email: string, password: string): Promise<boolean> {
        const answer = await api<{ two_factor: true } | undefined>('POST', '/auth/login', { email, password });
        if (answer?.two_factor) {
            return true;
        }
        await load();

        return false;
    }

    async function answerChallenge(code: string) {
        await api('POST', '/auth/two-factor-challenge', { code });
        await load();
    }

    async function signOut() {
        await api('POST', '/auth/logout');
        me.value = null;
    }

    async function choose(tenantId: number, branchId: number | null) {
        await api('PUT', '/me/context', { tenant_id: tenantId, branch_id: branchId });
        await load();
    }

    /** Whether the permission is held for the whole organization. The server checks it again. */
    const can = (permission: string) => context.value?.tenant_permissions.includes(permission) ?? false;

    /** Whether the permission is held in the selected branch. */
    const here = (permission: string) => context.value?.permissions.includes(permission) ?? false;

    return { me, loaded, context, branch, load, signIn, answerChallenge, signOut, choose, can, here };
});
