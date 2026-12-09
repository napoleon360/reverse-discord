import type { Domain } from './site.svelte';

let observer: IntersectionObserver | undefined;

function revealObserver(): IntersectionObserver {
	observer ??= new IntersectionObserver(
		(entries) => {
			for (const entry of entries) {
				if (entry.isIntersecting) {
					entry.target.classList.add('in');
					observer?.unobserve(entry.target);
				}
			}
		},
		{ rootMargin: '0px 0px -8% 0px', threshold: 0.05 }
	);
	return observer;
}

export function reveal(node: HTMLElement) {
	node.classList.add('reveal');
	const watcher = revealObserver();
	watcher.observe(node);
	const guard = window.setTimeout(() => node.classList.add('in'), 2400);
	return {
		destroy() {
			window.clearTimeout(guard);
			watcher.unobserve(node);
		}
	};
}

export function glow(node: HTMLElement) {
	node.classList.add('glow');
	const move = (event: PointerEvent) => {
		const box = node.getBoundingClientRect();
		node.style.setProperty('--mx', `${event.clientX - box.left}px`);
		node.style.setProperty('--my', `${event.clientY - box.top}px`);
	};
	node.addEventListener('pointermove', move);
	return {
		destroy() {
			node.removeEventListener('pointermove', move);
		}
	};
}

export function slider(node: HTMLElement, key: unknown) {
	const place = () => {
		const active = node.querySelector<HTMLElement>('[data-active="true"]');
		const bar = node.querySelector<HTMLElement>('[data-slider]');
		if (!bar) return;
		if (!active) {
			bar.style.setProperty('opacity', '0');
			return;
		}
		const outer = node.getBoundingClientRect();
		const inner = active.getBoundingClientRect();
		bar.style.setProperty('opacity', '1');
		bar.style.setProperty('width', `${inner.width}px`);
		bar.style.setProperty('transform', `translate3d(${inner.left - outer.left + node.scrollLeft}px, 0, 0)`);
	};
	const resize = new ResizeObserver(place);
	resize.observe(node);
	queueMicrotask(place);
	document.fonts?.ready.then(place).catch(() => undefined);
	return {
		update(_next: unknown) {
			void key;
			requestAnimationFrame(place);
		},
		destroy() {
			resize.disconnect();
		}
	};
}

async function writeClipboard(text: string): Promise<boolean> {
	try {
		await navigator.clipboard.writeText(text);
		return true;
	} catch {
		const area = document.createElement('textarea');
		area.value = text;
		area.setAttribute('readonly', '');
		area.className = 'sr-only';
		document.body.appendChild(area);
		area.select();
		const done = document.execCommand('copy');
		area.remove();
		return done;
	}
}

export async function copyText(text: string, button: HTMLElement): Promise<void> {
	const done = await writeClipboard(text);
	if (!done) return;
	button.classList.add('copied');
	const label = button.querySelector('.copy-label');
	const before = label?.textContent ?? '';
	if (label) label.textContent = 'Copié';
	window.setTimeout(() => {
		button.classList.remove('copied');
		if (label) label.textContent = before;
	}, 1600);
}

function applyDomain(node: HTMLElement, domain: Domain, flash: boolean): void {
	for (const span of node.querySelectorAll<HTMLElement>('[data-dyn]')) {
		const value = span.dataset.dyn === 'host' ? domain.host : domain.origin;
		if (span.textContent === value) continue;
		span.textContent = value;
		if (flash) {
			span.classList.remove('flash');
			void span.offsetWidth;
			span.classList.add('flash');
		}
	}
}

export function enhance(node: HTMLElement, params: { domain: Domain; key: string }) {
	let key = params.key;
	const click = (event: MouseEvent) => {
		const target = event.target as HTMLElement | null;
		const button = target?.closest<HTMLElement>('button.copy');
		if (button) {
			const code = button.closest('figure')?.querySelector('pre');
			if (code) void copyText(code.textContent ?? '', button);
			return;
		}
		const anchor = target?.closest<HTMLAnchorElement>('a.anchor');
		if (anchor) {
			const link = new URL(anchor.getAttribute('href') ?? '', window.location.href).toString();
			void writeClipboard(link).then((done) => {
				if (!done) return;
				anchor.classList.add('copied');
				window.setTimeout(() => anchor.classList.remove('copied'), 1400);
			});
		}
	};
	node.addEventListener('click', click);
	for (const pre of node.querySelectorAll('figure.code pre')) {
		pre.setAttribute('tabindex', '0');
	}
	applyDomain(node, params.domain, false);
	return {
		update(next: { domain: Domain; key: string }) {
			const same = next.key === key;
			key = next.key;
			queueMicrotask(() => {
				for (const pre of node.querySelectorAll('figure.code pre')) {
					pre.setAttribute('tabindex', '0');
				}
				applyDomain(node, next.domain, same);
			});
		},
		destroy() {
			node.removeEventListener('click', click);
		}
	};
}

export function scrollable(node: HTMLElement) {
	node.tabIndex = 0;
}

export function tweenText(node: HTMLElement, value: number) {
	let shown = value;
	let frame = 0;
	const format = (current: number, target: number) => (Number.isInteger(target) ? String(Math.round(current)) : current.toFixed(1).replace('.', ','));
	node.textContent = format(value, value);
	return {
		update(next: number) {
			cancelAnimationFrame(frame);
			if (window.matchMedia('(prefers-reduced-motion: reduce)').matches) {
				shown = next;
				node.textContent = format(next, next);
				return;
			}
			const from = shown;
			const started = performance.now();
			const step = (now: number) => {
				const progress = Math.min(1, (now - started) / 420);
				const eased = 1 - Math.pow(1 - progress, 4);
				shown = from + (next - from) * eased;
				node.textContent = format(shown, next);
				if (progress < 1) frame = requestAnimationFrame(step);
				else shown = next;
			};
			frame = requestAnimationFrame(step);
		},
		destroy() {
			cancelAnimationFrame(frame);
		}
	};
}
