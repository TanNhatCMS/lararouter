import { useEffect, useState } from 'react';

import Layout from '../components/Layout';
import { api } from '../lib/api';

interface Combo {
    id: string;
    name: string;
    kind: string | null;
    models: string[];
}

export default function Combos() {
    const [combos, setCombos] = useState<Combo[]>([]);
    const [name, setName] = useState('');
    const [models, setModels] = useState('claude/claude-sonnet-5,groq/llama-3.3-70b-versatile');
    const [error, setError] = useState('');

    function load() {
        void api('/api/v1/combos')
            .then((d) => setCombos((d as { data: Combo[] }).data))
            .catch((e: unknown) => setError(e instanceof Error ? e.message : 'Không tải được combos.'));
    }

    useEffect(load, []);

    async function add(e: React.FormEvent) {
        e.preventDefault();
        setError('');
        try {
            await api('/api/v1/combos', {
                method: 'POST',
                body: JSON.stringify({
                    name,
                    kind: 'fallback',
                    models: models.split(',').map((s) => s.trim()).filter(Boolean),
                }),
            });
            setName('');
            load();
        } catch (err) {
            setError(err instanceof Error ? err.message : 'Thêm combo thất bại.');
        }
    }

    return (
        <Layout>
            <h1 className="mb-4 text-2xl font-bold">Combos</h1>
            <p className="mb-4 text-sm text-zinc-500">
                Combo fallback: gọi model theo tên combo, hệ thống thử lần lượt từng model trong danh sách.
            </p>
            {error ? <p className="mb-3 text-sm text-red-700">{error}</p> : null}
            <form onSubmit={add} className="mb-6 flex gap-2 rounded border bg-white p-4 text-sm">
                <input
                    placeholder="Tên combo"
                    value={name}
                    onChange={(e) => setName(e.target.value)}
                    className="rounded border px-3 py-2"
                />
                <input
                    placeholder="provider/model, ..."
                    value={models}
                    onChange={(e) => setModels(e.target.value)}
                    className="flex-1 rounded border px-3 py-2"
                />
                <button type="submit" className="rounded bg-red-600 px-4 py-2 font-semibold text-white">
                    Thêm
                </button>
            </form>
            <table className="w-full rounded border bg-white text-sm">
                <thead>
                    <tr className="border-b text-left">
                        <th className="px-3 py-2">Tên</th>
                        <th className="px-3 py-2">Kind</th>
                        <th className="px-3 py-2">Models</th>
                    </tr>
                </thead>
                <tbody>
                    {combos.map((c) => (
                        <tr key={c.id} className="border-b">
                            <td className="px-3 py-2">{c.name}</td>
                            <td className="px-3 py-2">{c.kind ?? '—'}</td>
                            <td className="px-3 py-2">{c.models.join(', ')}</td>
                        </tr>
                    ))}
                </tbody>
            </table>
        </Layout>
    );
}
