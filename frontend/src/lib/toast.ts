import { ref } from 'vue';

/** What was just done, shown for a few seconds in the corner and read out to screen readers. */
export const toast = ref('');
let timer = 0;

export function notify(message: string) {
    clearTimeout(timer);
    toast.value = message;
    timer = window.setTimeout(() => (toast.value = ''), 5000);
}
