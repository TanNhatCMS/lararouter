import { Link, usePage } from '@inertiajs/react';
import { type ReactNode } from 'react';

import { logout } from '../lib/api';

const nav = [
    { href: '/', label: 'Dashboard' },
    { href: '/providers', label: 'Providers' },
    { href: '/combos', label: 'Combos' },
    { href: '/keys', label: 'API Keys' },
    { href: '/usage', label: 'Usage' },
    { href: '/settings', label: 'Settings' },
];

export default function Layout({ children }: { children: ReactNode }) {
    const { url } = usePage();
    return (
        <div className="min-h-screen bg-zinc-50 text-zinc-900">
            <header className="border-b border-zinc-200 bg-white">
                <div className="mx-auto flex max-w-6xl items-center gap-6 px-4 py-3">
                    <span className="text-lg font-bold">LaraRouter</span>
                    <nav className="flex gap-4 text-sm">
                        {nav.map((n) => (
                            <Link
                                key={n.href}
                                href={n.href}
                                className={url === n.href ? 'font-semibold text-red-600' : 'text-zinc-600 hover:text-zinc-900'}
                            >
                                {n.label}
                            </Link>
                        ))}
                    </nav>
                    <button
                        type="button"
                        className="ml-auto text-sm text-zinc-600 hover:text-zinc-900"
                        onClick={() => {
                            void logout().then(() => {
                                window.location.href = '/login';
                            });
                        }}
                    >
                        Đăng xuất
                    </button>
                </div>
            </header>
            <main className="mx-auto max-w-6xl px-4 py-6">{children}</main>
        </div>
    );
}
