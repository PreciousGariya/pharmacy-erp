import { api } from './api';

export type Job = 'invoices' | 'prescriptions' | 'questions';

export interface Assistant {
    /** Who gets what is sent. Null when the server has none. */
    provider: string | null;
    settings: Record<Job, boolean>;
}

export const loadAssistant = async () => (await api<{ data: Assistant }>('GET', '/assistant')).data;

/** The provider's name when the job is on. Without an answer it counts as off: every form works without it. */
export async function assistantFor(job: Job): Promise<string | undefined> {
    const assistant = await loadAssistant().catch(() => undefined);

    return (assistant?.settings[job] && assistant.provider) || undefined;
}
