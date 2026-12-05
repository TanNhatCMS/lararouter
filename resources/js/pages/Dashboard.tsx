import { useEffect, useState } from 'react';

import Layout from '../components/Layout';
import { api } from '../lib/api';

interface Stats {
    total_prompt_tokens: number;
    total_completion_tokens: number;
    total_requests: number;
    by_provider: Record<string, { prompt_tokens: number; completion_tokens: number; requests: number }>;
}

export default function Dashboard() {
    const [stats, setStats] = useState<Stats | null>(null);
    const [error, setError] = useState('');

    useEffect(() => {
        void api('/api/v1/usage/stats')
            .then((d) => setStats((d as { data: Stats }).data))
            .catch((e: unknown) => setError(e instanceof Error ? e.message : 'Không tải được thống kê.'));
    }, []);

    return (
        <Layout>
            <h1 className="mb-4 text-2xl font-bold">Dashboard</h1>
            {error ? <p className="mb-3 text-sm text-red-700">{error}</p> : null}
            {stats ? (
                <div className="grid grid-cols-3 gap-4">
                    <div className="rounded border bg-white p-4">
                        <div className="text-sm text-zinc-500">Requests</div>
                        <div className="text-2xl font-bold">{stats.total_requests}</div>
                    </div>
                    <div className="rounded border bg-white p-4">
                        <div className="text-sm text-zinc-500">Prompt tokens</div>
                        <div className="text-2xl font-bold">{stats.total_prompt_tokens}</div>
                    </div>
                    <div className="rounded border bg-white p-4">
                        <div className="text-sm text-zinc-500">Completion tokens</div>
                        <div className="text-2xl font-bold">{stats.total_completion_tokens}</div>
                    </div>
                </div>
            ) : (
                <p className="text-sm text-zinc-500">Đang tải…</p>
            )}
            {stats && Object.keys(stats.by_provider).length > 0 ? (
                <table className="mt-6 w-full rounded border bg-white text-sm">
                    <thead>
                        <tr className="border-b text-left">
                            <th className="px-3 py-2">Provider</th>
                            <th className="px-3 py-2">Requests</th>
                            <th className="px-3 py-2">Prompt</th>
                            <th className="px-3 py-2">Completion</th>
                        </tr>
                    </thead>
                    <tbody>
                        {Object.entries(stats.by_provider).map(([name, v]) => (
                            <tr key={name} className="border-b">
                                <td className="px-3 py-2">{name}</td>
                                <td className="px-3 py-2">{v.requests}</td>
                                <td className="px-3 py-2">{v.prompt_tokens}</td>
                                <td className="px-3 py-2">{v.completion_tokens}</td>
                            </tr>
                        ))}
                    </tbody>
                </table>
            ) : null}
            <p className="mt-6 text-sm text-zinc-500">
                Endpoint tương thích: <code>http://localhost:20128/v1</code> — dùng API key hoặc JWT access token.
            </p>
        </Layout>
    );
}
