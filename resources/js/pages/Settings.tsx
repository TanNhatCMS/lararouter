import { useEffect, useState } from 'react';

import Layout from '../components/Layout';
import { api } from '../lib/api';

export default function Settings() {
    const [settings, setSettings] = useState('{}');
    const [notice, setNotice] = useState('');
    const [error, setError] = useState('');

    useEffect(() => {
        void api('/api/v1/settings')
            .then((d) => setSettings(JSON.stringify((d as { data: { settings: unknown } }).data.settings ?? {}, null, 2)))
            .catch((e: unknown) => setError(e instanceof Error ? e.message : 'Không tải được settings.'));
    }, []);

    async function save(e: React.FormEvent) {
        e.preventDefault();
        setError('');
        setNotice('');
        try {
            const parsed: unknown = JSON.parse(settings);
            await api('/api/v1/settings', { method: 'PUT', body: JSON.stringify({ settings: parsed }) });
            setNotice('Đã lưu settings.');
        } catch (err) {
            setError(err instanceof Error ? err.message : 'Lưu settings thất bại (kiểm tra JSON).');
        }
    }

    return (
        <Layout>
            <h1 className="mb-4 text-2xl font-bold">Settings</h1>
            <p className="mb-4 text-sm text-zinc-500">
                Settings JSON (id=1): RTK bật/tắt (<code>tokenSavers</code>), combo strategies, cloudEnabled=false.
            </p>
            {error ? <p className="mb-3 text-sm text-red-700">{error}</p> : null}
            {notice ? <p className="mb-3 text-sm text-green-700">{notice}</p> : null}
            <form onSubmit={save}>
                <textarea
                    value={settings}
                    onChange={(e) => setSettings(e.target.value)}
                    rows={16}
                    className="w-full rounded border bg-white px-3 py-2 font-mono text-sm"
                />
                <button type="submit" className="mt-3 rounded bg-red-600 px-4 py-2 text-sm font-semibold text-white">
                    Lưu
                </button>
            </form>
        </Layout>
    );
}
