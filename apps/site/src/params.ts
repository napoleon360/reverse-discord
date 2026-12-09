import { defineParams } from '@sveltejs/kit/params';
import { FEATURE_SLUGS, GUIDE_SLUGS } from '#lib/slugs.ts';

export const params = defineParams({
	guide: (param) => (GUIDE_SLUGS.includes(param) ? param : undefined),
	feature: (param) => (FEATURE_SLUGS.includes(param) ? param : undefined)
});
