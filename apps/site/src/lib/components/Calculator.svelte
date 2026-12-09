<script lang="ts">
	import { tweenText } from '#lib/actions.ts';

	let users = $state(40);
	let voice = $state(5);
	let shares = $state(1);
	let nex = $state(true);

	const ram = $derived(Math.round(18.5 + users * 0.52 + voice * 0.81 + (nex ? 384 : 0)));
	const cpu = $derived(Math.round((users * 0.0327 + voice * 0.92) * 10) / 10);
	const speakers = $derived(Math.min(voice, 2));
	const audio = $derived((speakers * Math.max(0, voice - 1) * 50) / 1000);
	const video = $derived(Math.min(shares, voice) * Math.max(0, voice - 1) * 6);
	const uplink = $derived(Math.round((audio + video) * 10) / 10);

	const verdict = $derived.by(() => {
		if (users > 200 || voice > 10 || video > 30) {
			return {
				tone: 'vps',
				title: 'Serveur x86_64 ou VPS',
				text: 'Cette charge dépasse les cibles fixées pour le Raspberry Pi 4 : 200 connexions, 10 personnes par salon vocal, un partage 1080p pour 5 spectateurs.'
			};
		}
		if (uplink > 30) {
			return {
				tone: 'warn',
				title: 'Raspberry Pi 4, si votre débit montant suit',
				text: 'Le Pi reste dans ses cibles, mais le partage d’écran demande un débit montant que peu de lignes domestiques offrent. Baissez la qualité à 720p, ou hébergez sur un VPS.'
			};
		}
		return {
			tone: 'pi',
			title: 'Raspberry Pi 4',
			text: 'Cette charge reste dans les cibles fixées pour le Pi 4. Elles n’ont pas encore été mesurées sur un vrai Pi.'
		};
	});
</script>

<div class="calc" data-testid="calculator">
	<div class="inputs">
		<label>
			<span class="name">Membres connectés en même temps</span>
			<output>{users}</output>
			<input type="range" min="5" max="400" step="5" bind:value={users} data-testid="calc-users" />
		</label>
		<label>
			<span class="name">Personnes dans le même salon vocal</span>
			<output>{voice}</output>
			<input type="range" min="0" max="20" step="1" bind:value={voice} data-testid="calc-voice" />
		</label>
		<label>
			<span class="name">Partages d’écran 1080p simultanés</span>
			<output>{shares}</output>
			<input type="range" min="0" max="4" step="1" bind:value={shares} data-testid="calc-shares" />
		</label>
		<label class="check">
			<input type="checkbox" bind:checked={nex} />
			<span>Réserver la mémoire du bot Nex (plafond de son unité systemd)</span>
		</label>
	</div>
	<div class="results">
		<dl>
			<div>
				<dt>Mémoire</dt>
				<dd><span class="num" use:tweenText={ram} data-testid="calc-ram">{ram}</span><span class="unit">Mio</span></dd>
			</div>
			<div>
				<dt>Processeur</dt>
				<dd><span class="num" use:tweenText={cpu} data-testid="calc-cpu">{cpu}</span><span class="unit">% d’un cœur de PC</span></dd>
			</div>
			<div>
				<dt>Débit montant</dt>
				<dd><span class="num" use:tweenText={uplink} data-testid="calc-uplink">{uplink}</span><span class="unit">Mbit/s</span></dd>
			</div>
		</dl>
		<div class="verdict" data-tone={verdict.tone} aria-live="polite" data-testid="calc-verdict">
			<p class="title">{verdict.title}</p>
			<p>{verdict.text}</p>
		</div>
	</div>
	<details class="method">
		<summary>D’où viennent ces chiffres</summary>
		<ul>
			<li>Mémoire : 18,5 Mio au repos pour <code>rcord-server</code> et <code>rcord-voice</code>, 0,52 Mio par connexion et 0,81 Mio par personne en vocal, d’après la campagne de mesure du dépôt (116 Mio à 200 connexions, 14,8 Mio à 10 personnes).</li>
			<li>Nex : 384 Mio, le seuil <code>MemoryHigh</code> de son unité.</li>
			<li>Processeur : 6,54 % d’un fil à 200 connexions et 9,19 % à 10 personnes qui parlent toutes, mesurés sur un Ryzen de bureau. Un Pi 4 est plusieurs fois plus lent, et il n’a pas été mesuré.</li>
			<li>Débit : deux personnes qui parlent en même temps, 50 kbit/s par flux audio relayé, et 6 Mbit/s par spectateur d’un partage 1080p (le plafond de rcord). Ce sont des hypothèses hautes.</li>
		</ul>
	</details>
</div>

<style>
	.calc {
		display: grid;
		grid-template-columns: minmax(0, 1fr) minmax(0, 1fr);
		border: 1px solid var(--rule-strong);
		border-radius: var(--radius-lg);
		background: var(--surface);
		overflow: hidden;
	}

	.inputs {
		display: grid;
		gap: 22px;
		padding: 24px;
		border-right: 1px solid var(--rule);
	}

	label {
		display: grid;
		grid-template-columns: minmax(0, 1fr) auto;
		gap: 8px 12px;
		align-items: baseline;
	}

	.name {
		font-weight: 560;
		font-size: 0.95rem;
	}

	output {
		font-family: var(--font-mono);
		font-weight: 600;
		font-size: 1.05rem;
		font-variant-numeric: tabular-nums;
	}

	input[type='range'] {
		grid-column: 1 / -1;
		width: 100%;
		height: 28px;
		accent-color: var(--accent-fill);
	}

	.check {
		grid-template-columns: auto minmax(0, 1fr);
		align-items: center;
		font-size: 0.9rem;
		color: var(--ink-2);
	}

	.check input {
		width: 18px;
		height: 18px;
		accent-color: var(--accent-fill);
	}

	.results {
		display: flex;
		flex-direction: column;
		padding: 24px;
		background: var(--surface-2);
	}

	dl {
		display: grid;
		gap: 14px;
		margin: 0;
	}

	dl div {
		display: grid;
		grid-template-columns: 130px minmax(0, 1fr);
		align-items: baseline;
		padding-bottom: 14px;
		border-bottom: 1px solid var(--rule);
	}

	dt {
		font-family: var(--font-mono);
		font-size: 0.78rem;
		color: var(--ink-2);
	}

	dd {
		margin: 0;
		display: flex;
		align-items: baseline;
		gap: 8px;
	}

	.num {
		font-family: var(--font-display);
		font-weight: 680;
		font-size: 2.4rem;
		letter-spacing: -0.04em;
		line-height: 1;
		font-variant-numeric: tabular-nums;
	}

	.unit {
		font-size: 0.85rem;
		color: var(--ink-2);
	}

	.verdict {
		margin-top: 18px;
		padding: 14px 16px;
		border: 1px solid var(--rule-strong);
		border-left: 3px solid var(--ok);
		border-radius: var(--radius);
		background: var(--surface);
		font-size: 0.92rem;
	}

	.verdict[data-tone='warn'] {
		border-left-color: var(--warn);
	}

	.verdict[data-tone='vps'] {
		border-left-color: var(--accent-fill);
	}

	.title {
		font-family: var(--font-display);
		font-weight: 660;
		font-size: 1.2rem;
		letter-spacing: -0.02em;
		margin-bottom: 4px;
	}

	.method {
		grid-column: 1 / -1;
		border-top: 1px solid var(--rule);
		padding: 0 24px;
		font-size: 0.875rem;
	}

	.method summary {
		min-height: 46px;
		display: flex;
		align-items: center;
		cursor: pointer;
		font-weight: 560;
	}

	.method ul {
		margin: 0 0 18px;
		padding-left: 1.2em;
		color: var(--ink-2);
	}

	.method li + li {
		margin-top: 6px;
	}

	@media (max-width: 860px) {
		.calc {
			grid-template-columns: 1fr;
		}

		.inputs {
			border-right: 0;
			border-bottom: 1px solid var(--rule);
			padding: 18px;
		}

		.results {
			padding: 18px;
		}

		input[type='range'] {
			height: 44px;
		}

		.num {
			font-size: 2rem;
		}

		dl div {
			grid-template-columns: 100px minmax(0, 1fr);
		}
	}
</style>
