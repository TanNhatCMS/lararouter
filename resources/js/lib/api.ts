// API client: dashboard dùng session cookie (không lưu JWT ở FE).
// XSRF-TOKEN cookie chứa token đã mã hóa — gửi lại URL-decoded trong
// X-XSRF-TOKEN (quy tắc LaraNAS). Login/refresh được miễn CSRF ở server.
function xsrfToken(): string | null {
    const m = document.cookie.match(/(?:^|; )XSRF-TOKEN=([^;]*)/);
    if (!m) return null;
    try {
        return decodeURIComponent(m[1]);
    } catch {
        return m[1];
    }
}

export async function api(path: string, init: RequestInit = {}): Promise<unknown> {
    const headers: Record<string, string> = {
        Accept: 'application/json',
        'Content-Type': 'application/json',
        ...((init.headers as Record<string, string> | undefined) ?? {}),
    };
    const xsrf = xsrfToken();
    if (xsrf && init.method && init.method !== 'GET') {
        headers['X-XSRF-TOKEN'] = xsrf;
    }
    const res = await fetch(path, { ...init, headers, credentials: 'include' });
    const text = await res.text();
    let data: unknown = null;
    try {
        data = text ? JSON.parse(text) : null;
    } catch {
        data = text;
    }
    if (!res.ok) {
        const msg =
            (data as { message?: string } | null)?.message ??
            `Request thất bại (${res.status})`;
        throw new Error(msg);
    }
    return data;
}

export async function login(email: string, password: string): Promise<void> {
    await api('/api/v1/auth/login', {
        method: 'POST',
        body: JSON.stringify({ email, password }),
    });
}

export async function logout(): Promise<void> {
    await api('/api/v1/auth/logout', { method: 'POST', body: JSON.stringify({}) });
}
