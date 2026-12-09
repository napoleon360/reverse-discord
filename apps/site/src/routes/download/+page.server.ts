import { codeBlock } from '#lib/server/markdown.ts';
import { siteConfig } from '#lib/siteConfig.ts';
import type { PageServerLoad } from './$types';

export const load: PageServerLoad = async () => {
	const { installer, checksums } = siteConfig.release;
	return {
		verify: await codeBlock(
			'powershell',
			`$attendu = (Select-String -Path .\\${checksums} -Pattern 'setup.exe').Line.Split(' ')[0]\n$obtenu = (Get-FileHash .\\${installer} -Algorithm SHA256).Hash\n$attendu -ieq $obtenu`
		),
		silent: await codeBlock('powershell', `.\\${installer} /P`),
		tabs: {
			docker: await codeBlock(
				'bash',
				`git clone ${siteConfig.cloneUrl}\ncd reverse-discord\ncp .env.example .env\ndocker compose -f deploy/docker/docker-compose.yml up -d --build`
			),
			pi: await codeBlock('bash', `sudo apt install caddy ufw python3-venv ffmpeg\n./tools/scripts/deploy-pi.sh pi@<ip-du-pi>\n./tools/scripts/deploy-pi.sh pi@<ip-du-pi> --firewall`),
			linux: await codeBlock(
				'bash',
				`git clone ${siteConfig.cloneUrl}\ncd reverse-discord\ncargo build --release -p rcord-server -p rcord-voice -p rcord-cli\n(cd apps/desktop/ui && npm ci && npx vite build)`
			),
			sources: await codeBlock('powershell', `git clone ${siteConfig.cloneUrl}\ncd reverse-discord\ncd apps\\desktop\\ui; npm ci; npx vite build; cd ..\\..\\..\n.\\tools\\scripts\\run-local.ps1`),
			health: await codeBlock('bash', 'curl -fsS {{origin}}/health')
		}
	};
};
