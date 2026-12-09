export const siteConfig = {
	name: 'rcord',
	tagline: 'Chat, vocal et partage d’écran auto-hébergés',
	description:
		'rcord est une plateforme de discussion auto-hébergée écrite en Rust : salons texte et vocaux, partage d’écran, chiffrement de bout en bout, mini-jeux et bot officiel, pensée pour un Raspberry Pi 4.',
	repoUrl: 'https://github.com/paulmacur/reverse-discord',
	releasesUrl: 'https://github.com/paulmacur/reverse-discord/releases/latest',
	allReleasesUrl: 'https://github.com/paulmacur/reverse-discord/releases',
	issuesUrl: 'https://github.com/paulmacur/reverse-discord/issues',
	cloneUrl: 'https://github.com/paulmacur/reverse-discord.git',
	defaultDomain: 'https://chat.exemple.fr',
	release: {
		installer: 'rcord_1.0.0_x64-setup.exe',
		portable: 'rcord-windows-x64-portable.zip',
		checksums: 'SHA256SUMS.txt'
	}
} as const;

export type SiteConfig = typeof siteConfig;
