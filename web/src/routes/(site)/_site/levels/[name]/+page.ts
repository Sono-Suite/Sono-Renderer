import { backendUrl } from '$lib/config';
import { error } from '@sveltejs/kit';
import type { PageLoad } from './$types';

type SonolusLevel = {
    name: string;
    title: string;
    artists: string;
    author: string;
    rating: number;

    cover: {
        url: string;
    };

    engine: {
        name?: string;
        title: string;
    };
};

type SonolusLevelDetails = {
    item: SonolusLevel;
    description?: string;
};

export const load: PageLoad = async ({ fetch, params }) => {
    const response = await fetch(
        backendUrl(`sonolus/levels/${encodeURIComponent(params.name)}`)
    );

    if (!response.ok) {
        throw error(response.status, 'Failed to load chart');
    }

    const details = await response.json();

    // These endpoints are public; sign-in is not required.
    const [statsResponse, commentsResponse] = await Promise.all([
        fetch(backendUrl(`api/community/levels/${encodeURIComponent(params.name)}`)),
        fetch(backendUrl(`api/community/levels/${encodeURIComponent(params.name)}/comments?page=0`))
    ]);
    const stats = statsResponse.ok ? await statsResponse.json() : null;
    const comments = commentsResponse.ok ? await commentsResponse.json() : null;

    return {
        level: details.item,
        communityStats: stats,
        communityComments: comments,
        description: details.description ?? '',
        hasCommunity: details.hasCommunity ?? false,
        leaderboards: details.leaderboards ?? [],
        sections: details.sections ?? []
    };
};