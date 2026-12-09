export type NavItem = { href: string; label: string; match: (path: string) => boolean };

const under = (prefix: string, except: string[] = []) => (path: string) =>
	(path === prefix || path.startsWith(`${prefix}/`)) && !except.some((entry) => path === entry || path.startsWith(`${entry}-`));

export const NAV: NavItem[] = [
	{ href: '/', label: 'Vitrine', match: (path) => path === '/' },
	{ href: '/fonctionnalites', label: 'Fonctionnalités', match: under('/fonctionnalites') },
	{ href: '/download', label: 'Télécharger', match: under('/download') },
	{ href: '/guides', label: 'Guides Serveur', match: under('/guides', ['/guides/nex']) },
	{ href: '/guides/nex', label: 'Bot Nex', match: (path) => path === '/guides/nex' || path.startsWith('/guides/nex-') },
	{ href: '/securite', label: 'Sécurité & E2EE', match: under('/securite') },
	{ href: '/depannage', label: 'Dépannage', match: under('/depannage') },
	{ href: '/faq', label: 'FAQ', match: under('/faq') }
];
