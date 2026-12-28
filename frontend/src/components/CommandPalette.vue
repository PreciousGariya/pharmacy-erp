<script setup lang="ts">
import { Search } from '@lucide/vue';
import { useEventListener } from '@vueuse/core';
import { type Component, computed, nextTick, ref, useId, watch } from 'vue';
import { useRouter } from 'vue-router';
import { Dialog, DialogContent, DialogDescription, DialogTitle } from '@/components/ui/dialog';
import { useNav } from '@/lib/nav';

/** Ctrl+K: goes to any page, or searches medicines, sales or customers for what was typed. */
const open = defineModel<boolean>('open', { required: true });
const router = useRouter();
const nav = useNav();
const term = ref('');
const active = ref(0);
const id = useId();

const pages = computed(() => nav.value.flatMap(({ label, links }) => links.map((link) => ({ ...link, group: label }))));
const choices = computed<{ to: string; label: string; icon: Component; group: string }[]>(() => {
    const typed = term.value.trim();
    const words = typed.toLowerCase().split(/\s+/);
    const found = pages.value.filter(({ label, group }) =>
        words.every((word) => `${label} ${group}`.toLowerCase().includes(word)),
    );
    const searches = ['/medicines', '/sales', '/customers']
        .map((path) => pages.value.find(({ to }) => to === path))
        .filter((page) => page && typed)
        .map((page) => ({
            to: `${page!.to}?search=${encodeURIComponent(typed)}`,
            label: `Search ${page!.label.toLowerCase()} for “${typed}”`,
            icon: Search,
            group: '',
        }));

    return [...found, ...searches];
});

useEventListener('keydown', (event) => {
    if (event.key.toLowerCase() === 'k' && (event.ctrlKey || event.metaKey)) {
        event.preventDefault();
        open.value = !open.value;
    }
});
watch(term, () => (active.value = 0));
watch(open, () => (term.value = ''));

async function move(step: number) {
    active.value = (active.value + step + choices.value.length) % (choices.value.length || 1);
    await nextTick();
    document.getElementById(`${id}-${active.value}`)?.scrollIntoView({ block: 'nearest' });
}

async function go(index = active.value) {
    const choice = choices.value[index];
    if (choice) {
        open.value = false;
        await router.push(choice.to);
    }
}
</script>

<template>
    <Dialog v-model:open="open">
        <DialogContent class="top-[15vh] translate-y-0 gap-0 overflow-hidden p-0" :show-close-button="false">
            <DialogTitle class="sr-only">Search and go to</DialogTitle>
            <DialogDescription class="sr-only">Type, choose with the arrow keys and press Enter.</DialogDescription>
            <div class="flex items-center gap-3 border-b px-4">
                <Search class="size-4 shrink-0 text-muted-foreground" aria-hidden="true" />
                <input
                    v-model="term"
                    type="text"
                    role="combobox"
                    aria-label="Search or go to a page"
                    aria-expanded="true"
                    :aria-controls="id"
                    :aria-activedescendant="choices.length ? `${id}-${active}` : undefined"
                    autocomplete="off"
                    placeholder="Go to a page, or type to search"
                    class="h-12 w-full bg-transparent text-sm outline-none placeholder:text-muted-foreground"
                    @keydown.down.prevent="move(1)"
                    @keydown.up.prevent="move(-1)"
                    @keydown.enter.prevent="go()"
                />
                <kbd class="rounded border px-1.5 py-0.5 text-xs text-muted-foreground">Esc</kbd>
            </div>
            <ul v-if="choices.length" :id role="listbox" aria-label="Results" class="max-h-80 overflow-y-auto p-2">
                <li
                    v-for="(choice, index) in choices"
                    :id="`${id}-${index}`"
                    :key="choice.to"
                    role="option"
                    :aria-selected="index === active"
                    class="flex cursor-pointer items-center gap-3 rounded-md px-3 py-2 text-sm aria-selected:bg-accent aria-selected:text-accent-foreground"
                    @mousemove="active = index"
                    @click="go(index)"
                >
                    <component :is="choice.icon" class="size-4 shrink-0" aria-hidden="true" />
                    <span class="truncate">{{ choice.label }}</span>
                    <span class="ml-auto text-xs text-muted-foreground">{{ choice.group }}</span>
                </li>
            </ul>
            <p v-else :id role="status" class="p-4 text-sm text-muted-foreground">Nothing found.</p>
        </DialogContent>
    </Dialog>
</template>
