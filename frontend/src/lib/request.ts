import { ref } from 'vue';
import { ApiError } from './api';

/** Tracks one request at a time: whether it runs, and the errors to show when it fails. */
export function useRequest() {
    const busy = ref(false);
    const error = ref('');
    const fields = ref<Record<string, string[]>>({});

    /** Runs `work` and returns whether it succeeded. Does nothing while another run is busy. */
    async function run(work: () => Promise<unknown>): Promise<boolean> {
        if (busy.value) {
            return false;
        }
        busy.value = true;
        error.value = '';
        fields.value = {};

        try {
            await work();
            return true;
        } catch (caught) {
            if (!(caught instanceof ApiError)) {
                throw caught;
            }
            fields.value = caught.fields;
            error.value =
                caught.status >= 500 && caught.requestId
                    ? `${caught.message} (request ${caught.requestId})`
                    : caught.message;
            return false;
        } finally {
            busy.value = false;
        }
    }

    return { busy, error, fields, run };
}
