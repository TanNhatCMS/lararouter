import { useState } from 'react';

import { login } from '../lib/api';

export default function Login() {
    const [email, setEmail] = useState('');
    const [password, setPassword] = useState('');
    const [error, setError] = useState('');
    const [busy, setBusy] = useState(false);

    async function submit(e: React.FormEvent) {
        e.preventDefault();
        setError('');
        setBusy(true);
        try {
            await login(email, password);
            window.location.href = '/';
        } catch (err) {
            setError(err instanceof Error ? err.message : 'Đăng nhập thất bại.');
        } finally {
            setBusy(false);
        }
    }

    return (
        <div className="flex min-h-screen items-center justify-center bg-zinc-50 px-4">
            <form onSubmit={submit} className="w-full max-w-sm rounded-lg border border-zinc-200 bg-white p-6">
                <h1 className="mb-1 text-xl font-bold">LaraRouter</h1>
                <p className="mb-4 text-sm text-zinc-500">Đăng nhập dashboard (tài khoản admin đã seed).</p>
                {error ? <p className="mb-3 rounded bg-red-50 px-3 py-2 text-sm text-red-700">{error}</p> : null}
                <label className="mb-3 block text-sm">
                    Email
                    <input
                        type="email"
                        required
                        value={email}
                        onChange={(e) => setEmail(e.target.value)}
                        className="mt-1 w-full rounded border border-zinc-300 px-3 py-2"
                    />
                </label>
                <label className="mb-4 block text-sm">
                    Mật khẩu
                    <input
                        type="password"
                        required
                        value={password}
                        onChange={(e) => setPassword(e.target.value)}
                        className="mt-1 w-full rounded border border-zinc-300 px-3 py-2"
                    />
                </label>
                <button
                    type="submit"
                    disabled={busy}
                    className="w-full rounded bg-red-600 px-3 py-2 text-sm font-semibold text-white disabled:opacity-50"
                >
                    {busy ? 'Đang đăng nhập…' : 'Đăng nhập'}
                </button>
            </form>
        </div>
    );
}
