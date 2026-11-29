import { error } from '@sveltejs/kit';

export function load() {
    error(404, 'This subdomain does not exist.');
}