<script setup lang="ts">
import { ChevronDown, LogOut, Menu, Pill, Search, X } from '@lucide/vue';
import { useStorage } from '@vueuse/core';
import { nextTick, ref, watch } from 'vue';
import { useRoute, useRouter } from 'vue-router';
import CommandPalette from '@/components/CommandPalette.vue';
import ErrorNote from '@/components/ErrorNote.vue';
import { Button } from '@/components/ui/button';
import { useNav } from '@/lib/nav';
import { useRequest } from '@/lib/request';
import { toast } from '@/lib/toast';
import { allowed } from '@/router';
import { useSession } from '@/stores/session';

const route = useRoute();
const router = useRouter();
const session = useSession();
const { busy, error, run } = useRequest();
const menuOpen = ref(false);
const main = ref<HTMLElement>();

const groups = useNav();
const searching = ref(false);
/** The groups this person folded away, remembered on this device. */
const folded = useStorage<string[]>('folded-menu', []);
const fold = (label: string) =>
    (folded.value = folded.value.includes(label)
        ? folded.value.filter((item) => item !== label)
        : [...folded.value, label]);

const initials = (name = '') =>
    name
        .split(/\s+/)
        .map((word) => word[0])
        .slice(0, 2)
        .join('')
        .toUpperCase();

// Screen reader and keyboard users start at the new page, not back at the menu...
watch(
    () => route.path,
    async () => {
        menuOpen.value = false;
        await nextTick();
        main.value?.focus();
    },
);

async function choose(tenantId: number, branchId: number | null) {
    await run(() => session.choose(tenantId, branchId));
    if (!allowed(route.meta)) {
        await router.push('/');
    }
}

async function signOut() {
    if (await run(session.signOut)) {
        await router.push('/sign-in');
    }
}

const selected = (event: Event) => Number((event.target as HTMLSelectElement).value);
</script>

<template>
    <a
        href="#content"
        class="sr-only z-50 rounded-md bg-primary px-3 py-2 text-primary-foreground focus:not-sr-only focus:absolute focus:left-2 focus:top-2"
    >
        Skip to content
    </a>
    <div class="min-h-screen md:grid md:grid-cols-[16rem_minmax(0,1fr)] print:block print:min-h-0">
        <aside class="border-b bg-card md:sticky md:top-0 md:flex md:h-screen md:flex-col md:border-b-0 md:border-r print:hidden">
            <div class="flex h-14 shrink-0 items-center justify-between gap-2 px-4 md:border-b">
                <span class="flex min-w-0 items-center gap-2.5 font-semibold">
                    <img
                        v-if="session.context?.logo_id"
                        :src="`/api/v1/company/logos/${session.context.logo_id}`"
                        alt=""
                        class="size-8 shrink-0 rounded-md bg-white object-contain"
                    />
                    <span v-else class="grid size-8 shrink-0 place-items-center rounded-md bg-primary text-primary-foreground">
                        <Pill class="size-4" aria-hidden="true" />
                    </span>
                    <span class="truncate">{{ session.context?.logo_id ? session.context.tenant.name : 'Pharmacy ERP' }}</span>
                </span>
                <Button
                    variant="ghost"
                    size="icon"
                    class="md:hidden"
                    aria-label="Menu"
                    aria-controls="navigation"
                    :aria-expanded="menuOpen"
                    @click="menuOpen = !menuOpen"
                >
                    <X v-if="menuOpen" />
                    <Menu v-else />
                </Button>
            </div>
            <nav id="navigation" aria-label="Main" class="overflow-y-auto p-3 md:block md:flex-1" :class="menuOpen ? 'block' : 'hidden'">
                <div v-for="group in groups" :key="group.label" class="mb-2">
                    <button
                        v-if="group.label"
                        type="button"
                        class="flex w-full items-center justify-between rounded-md px-3 py-1.5 text-xs font-medium text-muted-foreground hover:text-foreground"
                        :aria-expanded="!folded.includes(group.label)"
                        @click="fold(group.label)"
                    >
                        {{ group.label }}
                        <ChevronDown class="size-3.5 transition-transform" :class="{ '-rotate-90': folded.includes(group.label) }" aria-hidden="true" />
                    </button>
                    <ul v-show="!folded.includes(group.label)" class="grid gap-0.5">
                        <li v-for="link in group.links" :key="link.to">
                            <RouterLink
                                :to="link.to"
                                class="flex items-center gap-2.5 rounded-md px-3 py-1.5 text-sm hover:bg-secondary"
                                :active-class="link.to === '/' ? '' : 'bg-accent font-medium text-accent-foreground'"
                                exact-active-class="bg-accent font-medium text-accent-foreground"
                            >
                                <component :is="link.icon" class="size-4 shrink-0" aria-hidden="true" />
                                {{ link.label }}
                            </RouterLink>
                        </li>
                    </ul>
                </div>
            </nav>
        </aside>

        <div class="min-w-0">
            <header class="z-20 flex min-h-14 flex-wrap items-center gap-3 border-b bg-card px-4 py-2 md:sticky md:top-0 md:px-6 print:hidden">
                <button
                    v-if="session.context"
                    type="button"
                    class="flex h-9 items-center gap-2 rounded-md border bg-background px-3 text-sm text-muted-foreground hover:border-input md:w-64"
                    aria-keyshortcuts="Control+K"
                    @click="searching = true"
                >
                    <Search class="size-4" aria-hidden="true" />
                    Jump to…
                    <kbd class="ml-auto hidden rounded border bg-card px-1.5 text-xs md:block" aria-hidden="true">Ctrl K</kbd>
                </button>
                <template v-if="session.context">
                    <label v-if="session.me!.tenants.length > 1" class="flex items-center gap-2 text-sm">
                        <span class="sr-only">Organization</span>
                        <select
                            class="select"
                            :value="session.context.tenant.id"
                            :disabled="busy"
                            @change="choose(selected($event), null)"
                        >
                            <option v-for="tenant in session.me!.tenants" :key="tenant.id" :value="tenant.id">
                                {{ tenant.name }}
                            </option>
                        </select>
                    </label>
                    <label v-if="session.context.branches.length" class="flex items-center gap-2 text-sm">
                        <span class="text-muted-foreground max-sm:sr-only">Branch</span>
                        <select
                            class="select"
                            :value="session.context.branch_id"
                            :disabled="busy"
                            @change="choose(session.context.tenant.id, selected($event))"
                        >
                            <option v-for="item in session.context.branches" :key="item.id" :value="item.id">
                                {{ item.name }}
                            </option>
                        </select>
                    </label>
                </template>
                <div class="ml-auto flex items-center gap-2">
                    <RouterLink to="/security" class="flex items-center gap-2 rounded-md px-2 py-1 text-sm hover:bg-secondary">
                        <span class="grid size-7 place-items-center rounded-full bg-accent text-xs font-semibold text-accent-foreground" aria-hidden="true">
                            {{ initials(session.me?.user.name) }}
                        </span>
                        <span class="sr-only">Security settings of </span><span class="max-sm:sr-only">{{ session.me?.user.name }}</span>
                    </RouterLink>
                    <Button variant="ghost" size="sm" :disabled="busy" @click="signOut">
                        <LogOut aria-hidden="true" /> <span class="max-sm:sr-only">Sign out</span>
                    </Button>
                </div>
            </header>
            <CommandPalette v-if="session.context" v-model:open="searching" />
            <div role="status" class="pointer-events-none fixed right-4 bottom-4 z-50 print:hidden">
                <p v-if="toast" class="rounded-lg bg-foreground px-4 py-3 text-sm text-background shadow-lg">{{ toast }}</p>
            </div>

            <main id="content" ref="main" tabindex="-1" class="mx-auto max-w-7xl p-4 outline-none md:p-8 print:max-w-none print:p-0">
                <ErrorNote :message="error" class="mb-4" />
                <!-- A new tenant, branch or search from the menu starts the page over, so no earlier data stays on screen... -->
                <RouterView
                    v-if="session.context || route.meta.platform || route.path === '/security'"
                    :key="`${session.context?.tenant.id}:${session.context?.branch_id}:${route.query.search ?? ''}`"
                />
                <template v-else>
                    <h1 class="text-2xl font-semibold">No access yet</h1>
                    <p class="mt-2 max-w-prose text-muted-foreground">
                        Your account isn’t an active member of an organization. Ask your administrator to add you.
                    </p>
                    <label v-if="session.me?.tenants.length" class="mt-4 grid max-w-xs gap-1.5 text-sm">
                        Or choose another organization
                        <select class="select" @change="choose(selected($event), null)">
                            <option value="" selected disabled>Choose…</option>
                            <option v-for="tenant in session.me.tenants" :key="tenant.id" :value="tenant.id">
                                {{ tenant.name }}
                            </option>
                        </select>
                    </label>
                </template>
            </main>
        </div>
    </div>
</template>
