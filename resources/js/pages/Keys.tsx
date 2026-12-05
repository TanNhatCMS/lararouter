import { useEffect, useState } from 'react';

import Layout from '../components/Layout';
import { api } from '../lib/api';

interface ApiKeyRow {
    id: string;
    name: string | null;
    isActive: boolean;
    createdAt: string;
    key?: string;
}

export default function Keys() {
    const [keys, setKeys] = useState<ApiKeyRow[]>([]);
    const [name, setName] = useState('');
    const [newKey, setNewKey] = useState('');
    const [error, setError] = useState('');

    function load() {
        void api('/api/v1/keys')
            .then((d) => setKeys((d as { data: ApiKeyRow[] }).data))
            .catch((e: unknown) => setError(e instanceof Error ? e.message : 'Không tải được API keys.'));
    }

    useEffect(load, []);

    async function add(e: React.FormEvent) {
        e.preventDefault();
        setError('');
        try {
            const d = (await api('/api/v1/keys', {
                method: 'POST',
                body: JSON.stringify({ name }),
            })) as { data: ApiKeyRow };
            setNewKey(d.data.key ?? '');
            setName('');
            load();
        } catch (err) {
            setError(err instanceof Error ? err.message : 'Tạo key thất bại.');
        }
    }

    return (
        <Layout>
            <h1 className="mb-4 text-2xl font-bold">API Keys</h1>
            <p className="mb-4 text-sm text-zinc-500">
                Key cho <code>/v1</code> (gửi dạng <code>Authorization: Bearer lr_…</code> hoặc <code>X-API-Key</code>).
                Key đầy đủ chỉ hiện 1 lần lúc tạo — server chỉ lưu SHA-256.
            </p>
            {error ? <p className="mb-3 text-sm text-red-700">{error}</p> : null}
            {newKey ? (
                <p className="mb-3 rounded bg-amber-50 px-3 py-2 text-sm">
                    Key mới (chỉ hiện 1 lần): <code className="font-mono">{newKey}</code>
                </p>
            ) : null}
            <form onSubmit={add} className="mb-6 flex gap-2 rounded border bg-white p-4 text-sm">
                <input
                    placeholder="Tên key (vd: claude-code)"
                    value={name}
                    onChange={(e) => setName(e.target.value)}
                    className="flex-1 rounded border px-3 py-2"
                />
                <button type="submit" className="rounded bg-red-600 px-4 py-2 font-semibold text-white">
                    Tạo key
                </button>
            </form>
            <table className="w-full rounded border bg-white text-sm">
                <thead>
                    <tr className="border-b text-left">
                        <th className="px-3 py-2">Tên</th>
                        <th className="px-3 py-2">Trạng thái</th>
                        <th className="px-3 py-2">Tạo lúc</th>
                    </tr>
                </thead>
                <tbody>
                    {keys.map((k) => (
                        <tr key={k.id} className="border-b">
                            <td className="px-3 py-2">{k.name ?? '—'}</td>
                            <td className="px-3 py-2">{k.isActive ? 'Active' : 'Revoked'}</td>
                            <td className="px-3 py-2">{k.createdAt}</td>
                        </tr>
                    ))}
                </tbody>
            </table>
        </Layout>
    );
}
