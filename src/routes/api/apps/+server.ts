import { json } from '@sveltejs/kit';
import { appStatus } from '#lib/server/artcraft.ts';
import type { RequestHandler } from './$types';

export const GET: RequestHandler = () => json({ apps: appStatus() });
