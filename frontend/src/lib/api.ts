export class ApiError extends Error {
    constructor(
        readonly status: number,
        readonly code: string,
        message: string,
        readonly fields: Record<string, string[]> = {},
        readonly requestId?: string,
    ) {
        super(message);
    }
}

let onSignedOut = () => {};

/** Runs when the server says the session has ended. */
export function whenSignedOut(callback: () => void) {
    onSignedOut = callback;
}

type Method = 'GET' | 'POST' | 'PUT' | 'PATCH' | 'DELETE';

/**
 * A key for a command that must happen once. Make it when a form opens and keep it until the command
 * succeeds: a retry after a lost answer then can't repeat it. A command that failed frees its key.
 */
export const newKey = () => crypto.randomUUID();

export async function api<T = void>(method: Method, path: string, body?: unknown, key?: string): Promise<T> {
    if (method !== 'GET' && !csrfToken()) {
        await send('GET', '/csrf-cookie');
    }

    let response = await send(method, path, body, key);

    // The token changes when a session ends or begins in another tab, so fetch it again once...
    if (response.headers.get('X-CSRF-Error') === 'token-mismatch') {
        await send('GET', '/csrf-cookie');
        response = await send(method, path, body, key);
    }

    const text = await response.text();
    if (response.ok) {
        return (text ? JSON.parse(text) : undefined) as T;
    }

    const error = parseError(text);
    if (response.status === 401) {
        onSignedOut();
    }

    throw new ApiError(
        response.status,
        error.code ?? 'server_error',
        error.message ?? 'The server didn’t answer as expected. Try again.',
        error.field_errors,
        error.request_id,
    );
}

async function send(method: Method, path: string, body?: unknown, key?: string): Promise<Response> {
    const headers: Record<string, string> = { Accept: 'application/json' };
    const token = csrfToken();
    if (token) {
        headers['X-XSRF-TOKEN'] = token;
    }
    if (key) {
        headers['Idempotency-Key'] = key;
    }
    const isForm = body instanceof FormData;
    if (body !== undefined && !isForm) {
        headers['Content-Type'] = 'application/json';
    }

    try {
        return await fetch(`/api/v1${path}`, { method, headers, body: isForm ? body : JSON.stringify(body) });
    } catch {
        throw new ApiError(0, 'offline', 'Can’t reach the server. Check your connection and try again.');
    }
}

function csrfToken(): string | undefined {
    const cookie = document.cookie.split('; ').find((row) => row.startsWith('XSRF-TOKEN='));

    return cookie && decodeURIComponent(cookie.slice('XSRF-TOKEN='.length));
}

function parseError(text: string): {
    code?: string;
    message?: string;
    field_errors?: Record<string, string[]>;
    request_id?: string;
} {
    try {
        return JSON.parse(text);
    } catch {
        return {};
    }
}
