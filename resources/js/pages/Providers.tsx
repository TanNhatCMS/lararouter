import { useEffect, useState } from 'react';

import Layout from '../components/Layout';
import { api } from '../lib/api';

interface ProviderDef {
    id: string;
    name: string;
    auth: string;
    models: string[];
    defaultModel: string;
}

interface Connection {
    id: string;
    provider: string;
    authType: string;
    name: string | null;
    isActive: boolean;
    hasCredentials: boolean;
    priority: number;
}

interface Loaded {
    connections: Connection[];
    providers: ProviderDef[];
}

export default function Providers() {
    const [data, setData] = useState<Loaded | null>(null);
    const [error, setError] = useState('');
    const [provider, setProvider] = useState('claude');
    const [apiKey, setApiKey] = useState('');
    const [notice, setNotice] = useState('');

    function load() {
        void api('/api/v1/providers')
            .then((d) => setData((d as { data: Loaded }).data))
            .catch((e: unknown) => setError(e instanceof Error ? e.message : 'Không tải được providers.'));
    }

    useEffect(load, []);

    async function addConnection(e: React.FormEvent) {
        e.preventDefault();
        setError('');
        setNotice('');
        try {
            await api('/api/v1/providers', {
                method: 'POST',
                body: JSON.stringify({
                    provider,
                    authType: 'api_key',
                    data: { apiKey },
                }),
            });
            setApiKey('');
            setNotice('Đã thêm connection.');
            load();
        } catch (err) {
            setError(err instanceof Error ? err.message : 'Thêm connection thất bại.');
        }
    }

    async function test(id: string) {
        setNotice('');
        try {
            const d = (await api(`/api/v1/providers/${id}/test`, { method: 'POST', body: JSON.stringify({}) })) as {
                data: { ok: boolean; message?: string };
            };
            setNotice(d.data.ok ? 'Test OK.' : `Test thất bại: ${d.data.message ?? ''}`);
        } catch (err) {
            setError(err instanceof Error ? err.message : 'Test thất bại.');
        }
    }

    return (
        <Layout>
            <h1 className="mb-4 text-2xl font-bold">Providers</h1>
            {error ? <p className="mb-3 text-sm text-red-700">{error}</p> : null}
            {notice ? <p className="mb-3 text-sm text-green-700">{notice}</p> : null}
            <form onSubmit={addConnection} className="mb-6 flex gap-2 rounded border bg-white p-4 text-sm">
                <select value={provider} onChange={(e) => setProvider(e.target.value)} className="rounded border px-2 py-2">
                    {(data?.providers ?? []).map((p) => (
                        <option key={p.id} value={p.id}>
                            {p.name} ({p.auth})
                        </option>
                    ))}
                </select>
                <input
                    type="password"
                    placeholder="API key / token (lưu mã hóa)"
                    value={apiKey}
                    onChange={(e) => setApiKey(e.target.value)}
                    className="flex-1 rounded border px-3 py-2"
                />
                <button type="submit" className="rounded bg-red-600 px-4 py-2 font-semibold text-white">
                    Thêm
                </button>
            </form>
            <p className="mb-4 text-sm text-zinc-500">
                OAuth (Claude / Codex / Antigravity): dùng flow authorize ở API. Kiro: paste token từ kiro-cli qua
                POST /api/v1/oauth/kiro/import.
            </p>
            <table className="w-full rounded border bg-white text-sm">
                <thead>
                    <tr className="border-b text-left">
                        <th className="px-3 py-2">Provider</th>
                        <th className="px-3 py-2">Tên</th>
                        <th className="px-3 py-2">Auth</th>
                        <th className="px-3 py-2">Ưu tiên</th>
                        <th className="px-3 py-2">Credentials</th>
                        <th className="px-3 py-2" />
                    </tr>
                </thead>
                <tbody>
                    {(data?.connections ?? []).map((c) => (
                        <tr key={c.id} className="border-b">
                            <td className="px-3 py-2">{c.provider}</td>
                            <td className="px-3 py-2">{c.name ?? '—'}</td>
                            <td className="px-3 py-2">{c.authType}</td>
                            <td className="px-3 py-2">{c.priority}</td>
                            <td className="px-3 py-2">{c.hasCredentials ? 'Có' : 'Chưa'}</td>
                            <td className="px-3 py-2">
                                <button type="button" className="text-red-600 underline" onClick={() => void test(c.id)}>
                                    Test
                                </button>
                            </td>
                        </tr>
                    ))}
                </tbody>
            </table>
        </Layout>
    );
}
