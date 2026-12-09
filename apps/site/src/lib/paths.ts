import { resolve } from '$app/paths';

export function basePath(): string {
	return resolve('/').replace(/\/$/, '');
}

export function link(path: string): string {
	return `${basePath()}${path}`;
}

export function stripBase(pathname: string): string {
	const base = basePath();
	const stripped = base !== '' && pathname.startsWith(base) ? pathname.slice(base.length) : pathname;
	const clean = stripped.replace(/\/+$/, '').replace(/\.html$/, '').replace(/\/index$/, '');
	return clean === '' ? '/' : clean;
}
