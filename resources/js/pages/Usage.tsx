import { useEffect, useState } from 'react';

import Layout from '../components/Layout';
import { api } from '../lib/api';

interface Row {
    id: number;
    timestamp: string;
    provider: string | null;
    model: string | null;
    promptTokens: number;
    completionTokens: number;
    status: string | null;
}

export default function Usage() {
    const [rows, setRows] = useState<Row[]>([]);
    const [error, setError] = useState('');

    useEffect(() => {
        void api('/api/v1/usage/history?limit=100')
            .then((d) => setRows((d as { data: Row[] }).data))
            .catch((e: unknown) => setError(e instanceof Error ? e.message : 'Không tải được usage.'));
    }, []);

    return (
        <Layout>
            <h1 className="mb-4 text-2xl font-bold">Usage</h1>
            {error ? <p className="mb-3 text-sm text-red-700">{error}</p> : null}
            <table className="w-full rounded border bg-white text-sm">
                <thead>
                    <tr className="border-b text-left">
                        <th className="px-3 py-2">Thời gian</th>
                        <th className="px-3 py-2">Provider</th>
                        <th className="px-3 py-2">Model</th>
                        <th className="px-3 py-2">Prompt</th>
                        <th className="px-3 py-2">Completion</th>
                        <th className="px-3 py-2">Trạng thái</th>
                    </tr>
                </thead>
                <tbody>
                    {rows.map((r) => (
                        <tr key={r.id} className="border-b">
                            <td className="px-3 py-2">{r.timestamp}</td>
                            <td className="px-3 py-2">{r.provider ?? '—'}</td>
                            <td className="px-3 py-2">{r.model ?? '—'}</td>
                            <td className="px-3 py-2">{r.promptTokens}</td>
                            <td className="px-3 py-2">{r.completionTokens}</td>
                            <td className="px-3 py-2">{r.status ?? '—'}</td>
                        </tr>
                    ))}
                </tbody>
            </table>
        </Layout>
    );
}
