<script lang="ts">
	import Check from '@lucide/svelte/icons/check';
	import FingerprintPattern from '@lucide/svelte/icons/fingerprint-pattern';
	import Gamepad2 from '@lucide/svelte/icons/gamepad-2';
	import Hash from '@lucide/svelte/icons/hash';
	import Headphones from '@lucide/svelte/icons/headphones';
	import Lock from '@lucide/svelte/icons/lock';
	import MessageSquare from '@lucide/svelte/icons/message-square';
	import Mic from '@lucide/svelte/icons/mic';
	import MonitorUp from '@lucide/svelte/icons/monitor-up';
	import ShieldCheck from '@lucide/svelte/icons/shield-check';
	import Video from '@lucide/svelte/icons/video';
	import Volume2 from '@lucide/svelte/icons/volume-2';
	import { slider } from '#lib/actions.ts';

	type ViewId = 'chat' | 'voice' | 'games' | 'secure';

	const VIEWS: Array<{ id: ViewId; label: string; caption: string }> = [
		{ id: 'chat', label: 'Messagerie', caption: 'Salons, fils, réactions, blocs de code colorés, recherche à filtres.' },
		{ id: 'voice', label: 'Vocal & Stream', caption: 'Relais média chiffré en DTLS-SRTP, partage d’écran jusqu’à 1440p, scène à quatre flux.' },
		{ id: 'games', label: 'Mini-jeux', caption: 'Huit jeux arbitrés par le serveur. Aux échecs, des bots de 400 à 2400 Elo.' },
		{ id: 'secure', label: 'E2EE & Passkeys', caption: 'Conversations secrètes chiffrées sur l’appareil, connexion par passkey ou QR Code.' }
	];

	const BOARD = [
		'T.FDRFCT',
		'PPP..PPP',
		'..C.P...',
		'...P....',
		'...p....',
		'..c..c..',
		'ppp.pppp',
		't.fdrf.t'
	];

	let view = $state<ViewId>('chat');
	let passkey = $state(false);

	const caption = $derived(VIEWS.find((entry) => entry.id === view)?.caption ?? '');
	const squares = BOARD.flatMap((row, rank) => [...row].map((piece, file) => ({ piece, dark: (rank + file) % 2 === 1, key: `${rank}-${file}` })));

	function keys(event: KeyboardEvent): void {
		const index = VIEWS.findIndex((entry) => entry.id === view);
		let next = index;
		if (event.key === 'ArrowRight') next = (index + 1) % VIEWS.length;
		else if (event.key === 'ArrowLeft') next = (index - 1 + VIEWS.length) % VIEWS.length;
		else return;
		event.preventDefault();
		const target = VIEWS[next];
		if (!target) return;
		view = target.id;
		document.getElementById(`demo-tab-${target.id}`)?.focus();
	}
</script>

<div class="demo" data-testid="demonstrator">
	<div class="tabs" role="tablist" aria-label="Aperçus de rcord" tabindex="-1" onkeydown={keys} use:slider={view}>
		{#each VIEWS as entry (entry.id)}
			<button
				type="button"
				role="tab"
				id="demo-tab-{entry.id}"
				aria-selected={view === entry.id}
				aria-controls="demo-panel"
				tabindex={view === entry.id ? 0 : -1}
				data-active={view === entry.id}
				data-testid="demo-{entry.id}"
				onclick={() => (view = entry.id)}>{entry.label}</button
			>
		{/each}
		<span class="pill" data-slider aria-hidden="true"></span>
	</div>

	<div class="window" role="tabpanel" id="demo-panel" aria-labelledby="demo-tab-{view}" data-view={view}>
		<div class="chrome" aria-hidden="true">
			<span class="app">rcord</span>
			<span class="where">
				{#if view === 'chat'}Atelier / général{:else if view === 'voice'}Atelier / Salon vocal{:else if view === 'games'}Atelier / Échecs{:else}Message privé / Camille{/if}
			</span>
			<span class="controls"><i></i><i></i><i></i></span>
		</div>
		<div class="body" aria-hidden="true">
			<div class="rail">
				<span class="srv on">At</span>
				<span class="srv">Jdr</span>
				<span class="srv">Dev</span>
				<span class="srv add">+</span>
			</div>
			<div class="channels">
				<p class="guild">Atelier</p>
				<p class="cat">Textuels</p>
				<p class="chan" class:on={view === 'chat'}><Hash size={13} strokeWidth={2} />général</p>
				<p class="chan"><Hash size={13} strokeWidth={2} />annonces</p>
				<p class="chan"><Hash size={13} strokeWidth={2} />entraide</p>
				<p class="cat">Vocaux</p>
				<p class="chan" class:on={view === 'voice' || view === 'games'}><Volume2 size={13} strokeWidth={2} />Salon vocal<span class="timer">12:48</span></p>
				<p class="who"><span class="av a1 talk">C</span>Camille</p>
				<p class="who"><span class="av a2">N</span>Noé<span class="live">LIVE</span></p>
				<p class="who"><span class="av a3">S</span>Sacha</p>
				<div class="me">
					<span class="av a4">V</span>
					<span class="me-name">Vous<small>En vocal</small></span>
					<Mic size={13} strokeWidth={2} />
					<Headphones size={13} strokeWidth={2} />
				</div>
			</div>

			{#key view}
				<div class="stage">
					{#if view === 'chat'}
						<div class="feed">
							<div class="msg m1">
								<span class="av a1">C</span>
								<div>
									<p class="meta"><b>Camille</b><span>14:02</span></p>
									<p>Le relais vocal tourne. Qui teste le partage d’écran ce soir ?</p>
								</div>
							</div>
							<div class="msg m2">
								<span class="av a2">N</span>
								<div>
									<p class="meta"><b>Noé</b><span>14:03</span></p>
									<p>Moi. J’ai ouvert le port du relais :</p>
									<pre><span class="k">sudo</span> ufw allow <span class="n">50000</span>/udp</pre>
									<p class="react"><span><Check size={11} strokeWidth={2.5} />3</span></p>
								</div>
							</div>
							<div class="msg m3">
								<span class="av a3">S</span>
								<div>
									<p class="meta"><b>Sacha</b><span>14:05</span><em>Silencieux</em></p>
									<p>Parfait. <span class="mention">@Camille</span> je lance une partie d’échecs après.</p>
								</div>
							</div>
						</div>
						<p class="typing"><span class="dots"><i></i><i></i><i></i></span>Camille est en train d’écrire…</p>
						<div class="composer"><MessageSquare size={13} strokeWidth={2} />Envoyer un message dans #général</div>
					{:else if view === 'voice'}
						<div class="scene">
							<div class="screen">
								<span class="badge">LIVE</span>
								<span class="quality">1080p · 60 i/s</span>
								<div class="code-lines"><i></i><i></i><i></i><i></i><i></i><i></i></div>
								<span class="owner"><MonitorUp size={12} strokeWidth={2} />Noé partage son écran</span>
							</div>
							<div class="tiles">
								<span class="tile talk"><span class="av a1">C</span>Camille</span>
								<span class="tile"><span class="av a3">S</span>Sacha</span>
								<span class="tile"><span class="av a4">V</span>Vous</span>
							</div>
						</div>
						<div class="dock">
							<span class="signal"><i></i><i></i><i></i></span>
							<span class="dock-text"><b>Voix connectée</b><small>relais SFU chiffré (DTLS-SRTP)</small></span>
							<span class="dock-btn"><Video size={13} strokeWidth={2} /></span>
							<span class="dock-btn on"><MonitorUp size={13} strokeWidth={2} /></span>
							<span class="dock-btn"><Gamepad2 size={13} strokeWidth={2} /></span>
						</div>
					{:else if view === 'games'}
						<div class="game">
							<div class="board">
								{#each squares as square (square.key)}
									<span class="sq" class:dark={square.dark}>
										{#if square.piece !== '.'}
											<span class="piece" class:white={square.piece === square.piece.toLowerCase()} class:move={square.key === '5-5'}>{square.piece.toUpperCase()}</span>
										{/if}
									</span>
								{/each}
							</div>
							<div class="side">
								<p class="player"><span class="av a2">N</span>Noé<span class="clock">04:12</span></p>
								<p class="moves">1. d4 d5<br />2. Cc3 Cc6<br />3. Cf3 e6</p>
								<p class="player mine"><span class="av a4">V</span>Vous<span class="clock run">03:57</span></p>
								<p class="hint">Bots de 400 à 2400 Elo</p>
							</div>
						</div>
					{:else}
						<div class="secret">
							<p class="banner"><Lock size={12} strokeWidth={2} />Conversation secrète. Le serveur ne peut pas lire ces messages.</p>
							<div class="msg">
								<span class="av a1">C</span>
								<div>
									<p class="meta"><b>Camille</b><span>09:41</span><Lock size={10} strokeWidth={2.5} /></p>
									<p>Voici la phrase de passe de la sauvegarde.</p>
								</div>
							</div>
							<p class="safety"><ShieldCheck size={13} strokeWidth={2} />Code de sécurité <code>4821 0937 5512</code> identique sur les deux appareils</p>
						</div>
					{/if}
				</div>
			{/key}

			{#if view === 'secure'}
				<div class="hello" class:done={passkey}>
					<p class="hello-title">Connexion à rcord</p>
					<span class="finger">
						<FingerprintPattern size={30} strokeWidth={1.5} />
						<Check size={30} strokeWidth={2} />
					</span>
					<p class="hello-text">{passkey ? 'Passkey vérifiée' : 'Utiliser une passkey'}</p>
				</div>
			{/if}
		</div>
		{#if view === 'secure'}
			<button type="button" class="try" onclick={() => (passkey = !passkey)} data-testid="demo-passkey">
				{passkey ? 'Recommencer' : 'Simuler Windows Hello'}
			</button>
		{/if}
	</div>
	<p class="caption" aria-live="polite">{caption}</p>
</div>

<style>
	.demo {
		--d-bg: #0f1218;
		--d-rail: #0a0c11;
		--d-col: #141820;
		--d-line: #232936;
		--d-ink: #e8ebf1;
		--d-mute: #98a0b0;
		--d-accent: #5b8cff;
		--d-ok: #2fc566;
		min-width: 0;
	}

	.tabs {
		position: relative;
		display: inline-flex;
		max-width: 100%;
		padding: 3px;
		border: 1px solid var(--rule-strong);
		border-radius: 999px;
		background: var(--surface);
		overflow-x: auto;
	}

	.tabs button {
		position: relative;
		z-index: 1;
		flex: none;
		min-height: 36px;
		padding: 0 14px;
		border: 0;
		border-radius: 999px;
		background: transparent;
		color: var(--ink-2);
		font-size: 0.85rem;
		font-weight: 560;
		white-space: nowrap;
		cursor: pointer;
		transition: color 0.25s ease;
	}

	.tabs button[aria-selected='true'] {
		color: var(--bg);
	}

	.pill {
		position: absolute;
		top: 3px;
		bottom: 3px;
		left: 0;
		width: 0;
		border-radius: 999px;
		background: var(--ink);
		transition:
			transform 0.5s var(--ease),
			width 0.5s var(--ease);
	}

	.window {
		position: relative;
		margin-top: 14px;
		border: 1px solid var(--d-line);
		border-radius: 10px;
		background: var(--d-bg);
		color: var(--d-ink);
		box-shadow: var(--shadow);
		overflow: hidden;
		font-size: 12px;
		line-height: 1.45;
	}

	.chrome {
		display: flex;
		align-items: center;
		gap: 10px;
		height: 30px;
		padding: 0 4px 0 12px;
		background: var(--d-rail);
		border-bottom: 1px solid var(--d-line);
	}

	.app {
		font-family: var(--font-display);
		font-weight: 700;
		letter-spacing: -0.03em;
		font-size: 13px;
	}

	.where {
		color: var(--d-mute);
		font-size: 11px;
		overflow: hidden;
		text-overflow: ellipsis;
		white-space: nowrap;
	}

	.controls {
		display: flex;
		margin-left: auto;
	}

	.controls i {
		position: relative;
		width: 34px;
		height: 30px;
	}

	.controls i::before {
		content: '';
		position: absolute;
		left: 12px;
		top: 14px;
		width: 10px;
		border-top: 1px solid var(--d-mute);
	}

	.controls i:nth-child(2)::before {
		top: 10px;
		height: 8px;
		border: 1px solid var(--d-mute);
		width: 8px;
	}

	.controls i:nth-child(3)::before {
		transform: rotate(45deg);
	}

	.controls i:nth-child(3)::after {
		content: '';
		position: absolute;
		left: 12px;
		top: 14px;
		width: 10px;
		border-top: 1px solid var(--d-mute);
		transform: rotate(-45deg);
	}

	.body {
		position: relative;
		display: grid;
		grid-template-columns: 46px 160px minmax(0, 1fr);
		height: 400px;
	}

	.rail {
		display: flex;
		flex-direction: column;
		align-items: center;
		gap: 8px;
		padding: 10px 0;
		background: var(--d-rail);
	}

	.srv {
		display: grid;
		place-items: center;
		width: 30px;
		height: 30px;
		border-radius: 10px;
		background: var(--d-col);
		color: var(--d-mute);
		font-size: 10px;
		font-weight: 700;
	}

	.srv.on {
		background: #2f5fd6;
		color: #fff;
	}

	.srv.add {
		border: 1px dashed var(--d-line);
		background: transparent;
	}

	.channels {
		display: flex;
		flex-direction: column;
		gap: 1px;
		padding: 10px 8px 8px;
		background: var(--d-col);
		border-right: 1px solid var(--d-line);
		min-width: 0;
	}

	.guild {
		font-family: var(--font-display);
		font-weight: 680;
		font-size: 13px;
		padding: 0 4px 8px;
		border-bottom: 1px solid var(--d-line);
		margin-bottom: 6px;
	}

	.cat {
		padding: 6px 4px 2px;
		color: var(--d-mute);
		font-size: 10px;
		font-weight: 600;
	}

	.chan {
		display: flex;
		align-items: center;
		gap: 6px;
		padding: 4px 6px;
		border-radius: 5px;
		color: var(--d-mute);
	}

	.chan.on {
		background: #222938;
		color: var(--d-ink);
	}

	.timer {
		margin-left: auto;
		color: var(--d-ok);
		font-family: var(--font-mono);
		font-size: 10px;
	}

	.who {
		display: flex;
		align-items: center;
		gap: 6px;
		padding: 2px 6px 2px 22px;
		color: var(--d-mute);
		font-size: 11px;
	}

	.av {
		flex: none;
		display: grid;
		place-items: center;
		width: 18px;
		height: 18px;
		border-radius: 50%;
		color: #fff;
		font-size: 9px;
		font-weight: 700;
	}

	.a1 {
		background: #b4532a;
	}

	.a2 {
		background: #2f6f4f;
	}

	.a3 {
		background: #6b4fa3;
	}

	.a4 {
		background: #2a5fb4;
	}

	.talk {
		box-shadow: 0 0 0 2px var(--d-ok);
		animation: talk 1.6s ease-in-out infinite;
	}

	.live {
		margin-left: auto;
		padding: 0 4px;
		border-radius: 3px;
		background: #d43d3d;
		color: #fff;
		font-size: 8px;
		font-weight: 800;
	}

	.me {
		display: flex;
		align-items: center;
		gap: 6px;
		margin-top: auto;
		padding: 6px;
		border: 1px solid var(--d-line);
		border-radius: 7px;
		background: var(--d-bg);
		color: var(--d-mute);
	}

	.me-name {
		display: flex;
		flex-direction: column;
		margin-right: auto;
		color: var(--d-ink);
		font-weight: 600;
		line-height: 1.2;
	}

	.me-name small {
		color: var(--d-ok);
		font-size: 9px;
		font-weight: 500;
	}

	.stage {
		display: flex;
		flex-direction: column;
		min-width: 0;
		padding: 12px;
		animation: stage-in 0.45s var(--ease);
	}

	.feed {
		display: flex;
		flex-direction: column;
		gap: 12px;
		flex: 1;
		min-height: 0;
	}

	.msg {
		display: flex;
		gap: 9px;
	}

	.msg .av {
		width: 26px;
		height: 26px;
		font-size: 11px;
	}

	.m1 {
		animation: stage-in 0.5s var(--ease) 0.05s both;
	}

	.m2 {
		animation: stage-in 0.5s var(--ease) 0.18s both;
	}

	.m3 {
		animation: stage-in 0.5s var(--ease) 0.31s both;
	}

	.meta {
		display: flex;
		align-items: center;
		gap: 7px;
	}

	.meta span,
	.meta em {
		color: var(--d-mute);
		font-size: 10px;
		font-style: normal;
	}

	.meta em {
		padding: 0 5px;
		border: 1px solid var(--d-line);
		border-radius: 999px;
	}

	.msg pre {
		margin: 5px 0 0;
		padding: 7px 9px;
		border: 1px solid var(--d-line);
		border-radius: 5px;
		background: var(--d-rail);
		font-size: 11px;
		overflow: hidden;
	}

	.msg .k {
		color: #8fb0ff;
	}

	.msg .n {
		color: #f5b546;
	}

	.react {
		margin-top: 5px;
	}

	.react span {
		display: inline-flex;
		align-items: center;
		gap: 4px;
		padding: 1px 7px;
		border: 1px solid var(--d-accent);
		border-radius: 999px;
		color: #b9ccff;
		font-size: 10px;
	}

	.mention {
		padding: 0 3px;
		border-radius: 3px;
		background: #23335c;
		color: #b9ccff;
	}

	.typing {
		display: flex;
		align-items: center;
		gap: 7px;
		margin-top: 8px;
		color: var(--d-mute);
		font-size: 10px;
	}

	.dots {
		display: inline-flex;
		gap: 3px;
	}

	.dots i {
		width: 4px;
		height: 4px;
		border-radius: 50%;
		background: var(--d-mute);
		animation: dot 1.2s ease-in-out infinite;
	}

	.dots i:nth-child(2) {
		animation-delay: 0.15s;
	}

	.dots i:nth-child(3) {
		animation-delay: 0.3s;
	}

	.composer {
		display: flex;
		align-items: center;
		gap: 8px;
		margin-top: 8px;
		padding: 9px 11px;
		border: 1px solid var(--d-line);
		border-radius: 7px;
		background: var(--d-col);
		color: var(--d-mute);
	}

	.scene {
		display: flex;
		flex-direction: column;
		gap: 8px;
		flex: 1;
		min-height: 0;
	}

	.screen {
		position: relative;
		flex: 1;
		min-height: 0;
		border: 1px solid var(--d-line);
		border-radius: 7px;
		background: #0a0c11;
		overflow: hidden;
	}

	.badge {
		position: absolute;
		top: 8px;
		left: 8px;
		padding: 1px 6px;
		border-radius: 3px;
		background: #d43d3d;
		color: #fff;
		font-size: 9px;
		font-weight: 800;
	}

	.quality {
		position: absolute;
		top: 8px;
		right: 8px;
		padding: 1px 6px;
		border-radius: 3px;
		background: rgba(255, 255, 255, 0.12);
		font-family: var(--font-mono);
		font-size: 9px;
	}

	.owner {
		position: absolute;
		left: 8px;
		bottom: 8px;
		display: inline-flex;
		align-items: center;
		gap: 5px;
		color: var(--d-mute);
		font-size: 10px;
	}

	.code-lines {
		position: absolute;
		inset: 34px 24px 30px;
		display: grid;
		align-content: start;
		gap: 9px;
	}

	.code-lines i {
		height: 5px;
		border-radius: 3px;
		background: #263047;
		transform-origin: 0 50%;
		animation: line 3.6s var(--ease) infinite;
	}

	.code-lines i:nth-child(1) {
		width: 46%;
	}

	.code-lines i:nth-child(2) {
		width: 72%;
		animation-delay: 0.25s;
		background: #2c4a86;
	}

	.code-lines i:nth-child(3) {
		width: 58%;
		animation-delay: 0.5s;
	}

	.code-lines i:nth-child(4) {
		width: 34%;
		animation-delay: 0.75s;
		background: #2d5a43;
	}

	.code-lines i:nth-child(5) {
		width: 66%;
		animation-delay: 1s;
	}

	.code-lines i:nth-child(6) {
		width: 40%;
		animation-delay: 1.25s;
	}

	.tiles {
		display: grid;
		grid-template-columns: repeat(3, 1fr);
		gap: 8px;
	}

	.tile {
		display: flex;
		align-items: center;
		gap: 7px;
		padding: 8px;
		border: 1px solid var(--d-line);
		border-radius: 7px;
		background: var(--d-col);
		font-size: 11px;
		min-width: 0;
	}

	.tile.talk {
		border-color: var(--d-ok);
		box-shadow: none;
		animation: none;
	}

	.dock {
		display: flex;
		align-items: center;
		gap: 8px;
		margin-top: 8px;
		padding: 7px 9px;
		border: 1px solid var(--d-line);
		border-radius: 7px;
		background: var(--d-col);
	}

	.signal {
		display: inline-flex;
		align-items: flex-end;
		gap: 2px;
		height: 14px;
	}

	.signal i {
		width: 3px;
		border-radius: 1px;
		background: var(--d-ok);
	}

	.signal i:nth-child(1) {
		height: 5px;
	}

	.signal i:nth-child(2) {
		height: 9px;
	}

	.signal i:nth-child(3) {
		height: 13px;
	}

	.dock-text {
		display: flex;
		flex-direction: column;
		margin-right: auto;
		line-height: 1.25;
		min-width: 0;
	}

	.dock-text b {
		color: var(--d-ok);
	}

	.dock-text small {
		color: var(--d-mute);
		font-size: 10px;
		white-space: nowrap;
		overflow: hidden;
		text-overflow: ellipsis;
	}

	.dock-btn {
		display: grid;
		place-items: center;
		width: 28px;
		height: 26px;
		border-radius: 6px;
		background: var(--d-bg);
		color: var(--d-mute);
	}

	.dock-btn.on {
		background: #173d27;
		color: var(--d-ok);
	}

	.game {
		display: grid;
		grid-template-columns: auto minmax(0, 1fr);
		gap: 12px;
		align-items: center;
		flex: 1;
	}

	.board {
		display: grid;
		grid-template-columns: repeat(8, 1fr);
		width: 236px;
		max-width: 100%;
		aspect-ratio: 1;
		border: 1px solid var(--d-line);
		border-radius: 5px;
		overflow: hidden;
	}

	.sq {
		display: grid;
		place-items: center;
		background: #2a3142;
	}

	.sq.dark {
		background: #1a2030;
	}

	.piece {
		display: grid;
		place-items: center;
		width: 68%;
		height: 68%;
		border-radius: 50%;
		background: #0c0f15;
		border: 1px solid #3a4359;
		color: #cfd6e4;
		font-family: var(--font-display);
		font-weight: 700;
		font-size: 10px;
	}

	.piece.white {
		background: #e8ebf1;
		border-color: #fff;
		color: #141518;
	}

	.piece.move {
		box-shadow: 0 0 0 2px var(--d-accent);
		animation: hop 3.2s var(--ease) infinite;
	}

	.side {
		display: flex;
		flex-direction: column;
		gap: 10px;
		min-width: 0;
	}

	.player {
		display: flex;
		align-items: center;
		gap: 7px;
		padding: 7px 8px;
		border: 1px solid var(--d-line);
		border-radius: 6px;
		background: var(--d-col);
	}

	.player.mine {
		border-color: var(--d-accent);
	}

	.clock {
		margin-left: auto;
		font-family: var(--font-mono);
		font-size: 11px;
		color: var(--d-mute);
	}

	.clock.run {
		color: var(--d-ink);
		animation: blink 1s steps(2, jump-none) infinite;
	}

	.moves {
		padding: 0 4px;
		font-family: var(--font-mono);
		font-size: 11px;
		color: var(--d-mute);
	}

	.hint {
		color: var(--d-mute);
		font-size: 10px;
	}

	.secret {
		display: flex;
		flex-direction: column;
		gap: 12px;
	}

	.banner {
		display: flex;
		align-items: center;
		gap: 7px;
		padding: 7px 10px;
		border: 1px solid #1f5a38;
		border-radius: 6px;
		background: #0f2a1a;
		color: #8fe0ac;
		font-size: 11px;
	}

	.safety {
		display: flex;
		flex-wrap: wrap;
		align-items: center;
		gap: 6px;
		color: var(--d-mute);
		font-size: 11px;
	}

	.safety code {
		color: var(--d-ink);
		font-size: 11px;
	}

	.safety :global(svg) {
		color: var(--d-ok);
	}

	.hello {
		position: absolute;
		right: 18px;
		bottom: 18px;
		display: grid;
		justify-items: center;
		gap: 8px;
		width: 200px;
		padding: 16px;
		border: 1px solid #3a4359;
		border-radius: 9px;
		background: #1b2130;
		box-shadow: 0 18px 40px -16px rgba(0, 0, 0, 0.8);
		animation: stage-in 0.5s var(--spring) 0.2s both;
	}

	.hello-title {
		color: var(--d-mute);
		font-size: 10px;
	}

	.finger {
		position: relative;
		display: grid;
		place-items: center;
		width: 52px;
		height: 52px;
		border-radius: 50%;
		background: #23335c;
		color: #b9ccff;
		transition: background-color 0.3s ease;
	}

	.finger :global(svg) {
		grid-area: 1 / 1;
		transition:
			transform 0.45s var(--spring),
			opacity 0.2s ease;
	}

	.finger :global(svg:last-child) {
		opacity: 0;
		transform: scale(0.3) rotate(-40deg);
	}

	.hello.done .finger {
		background: #173d27;
		color: var(--d-ok);
	}

	.hello.done .finger :global(svg:first-child) {
		opacity: 0;
		transform: scale(0.3);
	}

	.hello.done .finger :global(svg:last-child) {
		opacity: 1;
		transform: none;
	}

	.hello-text {
		font-weight: 600;
	}

	.try {
		position: absolute;
		left: 226px;
		bottom: 18px;
		min-height: 32px;
		padding: 0 12px;
		border: 1px solid #3a4359;
		border-radius: 6px;
		background: #1b2130;
		color: var(--d-ink);
		font-size: 11px;
		cursor: pointer;
	}

	.try:hover {
		border-color: var(--d-accent);
	}

	.caption {
		margin-top: 12px;
		min-height: 2.9em;
		color: var(--ink-2);
		font-size: 0.9rem;
		max-width: 58ch;
	}

	@keyframes stage-in {
		from {
			opacity: 0;
			transform: translateY(8px);
		}
	}

	@keyframes talk {
		50% {
			opacity: 0.55;
		}
	}

	@keyframes dot {
		0%,
		60%,
		100% {
			transform: translateY(0);
			opacity: 0.5;
		}
		30% {
			transform: translateY(-3px);
			opacity: 1;
		}
	}

	@keyframes line {
		0% {
			transform: scaleX(0);
			opacity: 0;
		}
		18%,
		82% {
			transform: scaleX(1);
			opacity: 1;
		}
		100% {
			transform: scaleX(1);
			opacity: 0;
		}
	}

	@keyframes hop {
		0%,
		55%,
		100% {
			transform: translate(0, 0);
		}
		70%,
		90% {
			transform: translate(-100%, -200%) translate(-16%, -32%);
		}
	}

	@keyframes blink {
		50% {
			opacity: 0.55;
		}
	}

	@media (max-width: 560px) {
		.body {
			grid-template-columns: minmax(0, 1fr);
			height: 330px;
		}

		.rail,
		.channels {
			display: none;
		}

		.board {
			width: 196px;
		}

		.piece {
			font-size: 9px;
		}

		.hello {
			right: 10px;
			bottom: 52px;
			width: 170px;
			padding: 12px;
		}

		.try {
			left: 12px;
			bottom: 10px;
			min-height: 36px;
		}

		.tabs button {
			padding: 0 11px;
			min-height: 40px;
		}
	}
</style>
